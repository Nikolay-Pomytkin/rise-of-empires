//! Game data resource - holds all loaded RON data and computed modifiers

use bevy_ecs::prelude::*;
use shared::{
    BuildingType, EntitySnapshot, EntityType, LibraryProject, PlayerId, PlayerSnapshot,
    ResourceBundle, ResourceType, Ruler, UnitType,
};
use std::collections::{BTreeMap, HashMap};

use crate::data::{BuildingDefs, EmpireData, TechEffect, TechTree, UnitDefs};

/// Unit stats, embedded at compile time so native and WASM builds agree.
const UNITS_ROE: &str = include_str!("../../../assets/data/units.roe");
/// Ages and technologies, embedded at compile time.
const TECHS_ROE: &str = include_str!("../../../assets/data/techs.roe");
/// Building stats, embedded at compile time.
const BUILDINGS_ROE: &str = include_str!("../../../assets/data/buildings.roe");
/// Goals, embedded at compile time.
const GOALS_ROE: &str = include_str!("../../../assets/data/goals.roe");

/// Resource holding all game data loaded from `.roe` files
#[derive(Resource, Debug, Clone)]
pub struct GameData {
    pub tech_tree: TechTree,
    pub unit_defs: UnitDefs,
    pub building_defs: BuildingDefs,
    /// The empires and their leaders, with the bonuses they give.
    pub empires: EmpireData,
    /// The rare resources, with what holding each gives.
    pub rares: crate::data::RareDefs,
    /// The goals of a match played with them, in the data's order.
    pub goals: Vec<shared::GoalDef>,
}

impl Default for GameData {
    fn default() -> Self {
        Self::embedded()
    }
}

impl GameData {
    /// Whether a player in `age` may buy and sell `resource` at a market:
    /// one the market trades ([`shared::traded`]), and oil only from the
    /// age that allows oil wells.
    pub fn market_trades(&self, age: &shared::AgeId, resource: shared::ResourceType) -> bool {
        if !shared::traded(resource) {
            return false;
        }
        if resource != shared::ResourceType::Oil {
            return true;
        }
        self.building_defs
            .for_type(shared::BuildingType::OilWell)
            .and_then(|def| def.required_age.as_deref())
            .is_none_or(|needed| self.tech_tree.age_reached(&age.0, needed))
    }

    /// Load and validate game data from RON strings
    pub fn load(tech_ron: &str, units_ron: &str, buildings_ron: &str) -> Result<Self, String> {
        let tech_tree = TechTree::from_ron(tech_ron).map_err(|err| format!("techs: {err}"))?;
        let mut unit_defs = UnitDefs::from_ron(units_ron).map_err(|err| format!("units: {err}"))?;
        let building_defs =
            BuildingDefs::from_ron(buildings_ron).map_err(|err| format!("buildings: {err}"))?;
        validate_ages(&tech_tree)?;
        validate_projects(&tech_tree)?;
        validate_upgrades(&tech_tree, &unit_defs, &building_defs)?;
        validate_aircraft(&tech_tree, &unit_defs, &building_defs)?;
        building_defs.validate_gate_upgrade_ladder(|age| tech_tree.get_age(age).is_some())?;
        for def in &building_defs.buildings {
            if let Some(age) = &def.required_age {
                if tech_tree.get_age(age).is_none() {
                    return Err(format!(
                        "buildings: '{}' needs unknown age '{age}'",
                        def.name
                    ));
                }
            }
        }
        // What a building requires can be built by the age it opens in.
        for def in &building_defs.buildings {
            for wanted in def.requires.iter().filter_map(|r| r.building()) {
                let Some(age) = building_defs
                    .for_type(wanted)
                    .and_then(|wanted| wanted.required_age.as_ref())
                else {
                    continue;
                };
                let in_time = def
                    .required_age
                    .as_ref()
                    .is_some_and(|opens| tech_tree.age_reached(opens, age));
                if !in_time {
                    return Err(format!(
                        "buildings: '{}' requires {wanted:?}, which opens in a later age ({age})",
                        def.name
                    ));
                }
            }
        }
        // Units a building requires can be trained by the age it opens in:
        // at a building with no age of its own, or one that opens by then.
        for def in &building_defs.buildings {
            for unit in def.requires.iter().filter_map(|r| match r {
                shared::Requirement::Units { unit, .. } => Some(*unit),
                _ => None,
            }) {
                let in_time = building_defs
                    .buildings
                    .iter()
                    .filter(|at| at.trains.contains(&unit))
                    .any(|at| match (&at.required_age, &def.required_age) {
                        (None, _) => true,
                        (Some(needed), Some(opens)) => tech_tree.age_reached(opens, needed),
                        (Some(_), None) => false,
                    });
                if !in_time {
                    return Err(format!(
                        "buildings: '{}' requires {unit:?}, which nothing trains by then",
                        def.name
                    ));
                }
            }
        }
        // A unit sent out every so often is a building's doing.
        for tech in &tech_tree.techs {
            if tech
                .effects
                .iter()
                .any(|effect| matches!(effect, TechEffect::FreeUnit { .. }))
            {
                return Err(format!("techs: '{}' can't send out units", tech.id));
            }
        }
        // A building unlocked by research is unlocked by a technology that
        // exists, researched somewhere that is there from the start.
        for def in &building_defs.buildings {
            let Some(id) = &def.unlocked_by else {
                continue;
            };
            let Some(tech) = tech_tree.get_tech(id) else {
                return Err(format!(
                    "buildings: {:?} is unlocked by {id}, which is not a technology",
                    def.building_type
                ));
            };
            let at = building_defs.for_type(tech.researched_at);
            if at.is_none_or(|at| at.unlocked_by.is_some()) {
                return Err(format!(
                    "buildings: {:?} is unlocked by {id}, researched at {:?}, which is not there from the start",
                    def.building_type, tech.researched_at
                ));
            }
        }
        let rares = crate::data::RareDefs::embedded().map_err(|err| format!("rares: {err}"))?;
        rares
            .validate(&tech_tree)
            .map_err(|err| format!("rares: {err}"))?;
        let goals: Vec<shared::GoalDef> =
            ron::from_str(GOALS_ROE).map_err(|err| format!("goals: {err}"))?;
        shared::validate_goals(&goals).map_err(|err| format!("goals: {err}"))?;
        let empires = crate::data::load_empire_data();
        unit_defs.load_signatures(&empires, &tech_tree)?;
        Ok(Self {
            tech_tree,
            unit_defs,
            building_defs,
            empires,
            rares,
            goals,
        })
    }

    /// The goal with id `id`.
    pub fn goal(&self, id: &str) -> Option<&shared::GoalDef> {
        self.goals.iter().find(|goal| goal.id == id)
    }

    /// The buildings researching `tech` unlocks, in the data file's order.
    pub fn unlocked_by(&self, tech: &str) -> Vec<&shared::BuildingDef> {
        self.building_defs
            .buildings
            .iter()
            .filter(|def| def.unlocked_by.as_deref() == Some(tech))
            .collect()
    }

    /// The data files compiled into this build.
    ///
    /// Panics if they do not parse. They are part of the binary, and
    /// `embedded_data_loads` in this module keeps them valid in CI.
    pub fn embedded() -> Self {
        Self::load(TECHS_ROE, UNITS_ROE, BUILDINGS_ROE)
            .unwrap_or_else(|err| panic!("embedded game data is invalid: {err}"))
    }
}

/// The ages run 1, 2, 3… with unique ids, each requiring the one before;
/// their eras start at 1, never go down and skip none; caps never fall; an
/// age's effects are only those an age may have (storage and borders); and
/// the research an advance needs is research the age before offers.
fn validate_ages(tree: &TechTree) -> Result<(), String> {
    if tree.ages.is_empty() {
        return Err("techs: there are no ages".into());
    }
    let mut ages: Vec<&crate::data::AgeDef> = tree.ages.iter().collect();
    ages.sort_by_key(|age| age.order);
    let mut previous: Option<&crate::data::AgeDef> = None;
    for (index, age) in ages.iter().enumerate() {
        let order = u32::try_from(index + 1).unwrap_or(u32::MAX);
        if age.order != order {
            return Err(format!(
                "techs: ages must be numbered 1, 2, 3…; '{}' is {}",
                age.id, age.order
            ));
        }
        if tree.ages.iter().filter(|a| a.id == age.id).count() > 1 {
            return Err(format!("techs: two ages are called '{}'", age.id));
        }
        if age.requires.as_deref() != previous.map(|p| p.id.as_str()) {
            return Err(format!(
                "techs: '{}' must require the age before it",
                age.id
            ));
        }
        let era_count = u8::try_from(tree.eras.len()).unwrap_or(u8::MAX).max(1);
        let first_era = previous.is_none() && age.era != 1;
        let era_jump = previous.is_some_and(|p| age.era != p.era && age.era != p.era + 1);
        if first_era || era_jump || age.era == 0 || age.era > era_count {
            return Err(format!("techs: '{}' is in era {}", age.id, age.era));
        }
        if previous.is_some_and(|p| age.population_cap < p.population_cap) {
            return Err(format!("techs: '{}' lowers the population cap", age.id));
        }
        for effect in &age.effects {
            if !matches!(
                effect,
                TechEffect::StorageBonus { .. } | TechEffect::BorderBonus { .. }
            ) {
                return Err(format!(
                    "techs: an age can raise storage or borders, not {effect:?} ('{}')",
                    age.id
                ));
            }
        }
        let mut tracks = std::collections::BTreeSet::new();
        for tech in tree.library_tracks_in(&age.id) {
            if !tracks.insert(&tech.line) {
                return Err(format!(
                    "techs: '{}' repeats a Library track in '{}'",
                    tech.id, age.id
                ));
            }
        }
        let offered = previous.map_or(0, |p| tree.library_tracks_in(&p.id).count());
        if age.needs_research as usize > offered {
            return Err(format!(
                "techs: '{}' needs {} Library tracks of the age before, which offers {offered}",
                age.id, age.needs_research
            ));
        }
        previous = Some(age);
    }
    if let Some(last) = previous {
        if usize::from(last.era) != tree.eras.len().max(1) {
            return Err(format!(
                "techs: there are {} eras, but the last age is in era {}",
                tree.eras.len(),
                last.era
            ));
        }
    }
    Ok(())
}

/// A project is a separate choice at the Library. No project may count
/// as a level, grant other effects or depend on another project.
fn validate_projects(tree: &TechTree) -> Result<(), String> {
    let mut projects = std::collections::BTreeSet::new();
    for tech in &tree.techs {
        if !tech
            .effects
            .iter()
            .any(|e| matches!(e, TechEffect::Project(_)))
        {
            continue;
        }
        if tech.researched_at != BuildingType::Library
            || tech.line.is_some()
            || !tech.requires.is_empty()
            || tree.age_of_tech(tech).order as usize != tree.ages.len()
            || !tech
                .project()
                .is_some_and(|project| projects.insert(project))
            || tree.techs.iter().filter(|t| t.id == tech.id).count() != 1
        {
            return Err(format!("techs: invalid Library project '{}'", tech.id));
        }
    }
    if !projects.is_empty() {
        for project in LibraryProject::ALL {
            if !projects.contains(&project)
                || tree.ages.iter().any(|age| {
                    !tree
                        .library_tracks_in(&age.id)
                        .any(|t| t.line.as_deref() == Some(project.track()))
                })
            {
                return Err(format!(
                    "techs: missing project or level for {}",
                    project.track()
                ));
            }
        }
    }
    Ok(())
}

/// A unit type that begins in a later era is trained only where that era has
/// come, aircraft only where they can live, and guns against aircraft better
/// with ages there are, one after another.
fn validate_aircraft(
    tree: &TechTree,
    units: &crate::data::UnitDefs,
    buildings: &crate::data::BuildingDefs,
) -> Result<(), String> {
    for building in &buildings.buildings {
        let opens = building
            .required_age
            .as_deref()
            .map_or(1, |age| tree.era_of(age));
        for unit in building.trains.iter().filter_map(|&u| units.for_type(u)) {
            if unit.first_era > opens {
                return Err(format!(
                    "buildings: '{}' trains '{}' before its era",
                    building.name, unit.id
                ));
            }
            if unit.flight.is_some() && building.squadrons == 0 {
                return Err(format!(
                    "buildings: '{}' trains '{}' but has no room for squadrons",
                    building.name, unit.id
                ));
            }
        }
        let mut before = 0;
        for age in building
            .anti_air
            .iter()
            .filter_map(|guns| guns.from_age.as_deref())
        {
            let order = tree.get_age(age).map_or(0, |age| age.order);
            if order <= before {
                return Err(format!(
                    "buildings: '{}' betters its guns in '{age}', which is no later age",
                    building.name
                ));
            }
            before = order;
        }
    }
    Ok(())
}

/// Every tier of a unit type past the first is reached by exactly one
/// technology, researched at a building that trains it, once its era has
/// come; each needs the one before. No more tiers than eras, and no upgrade
/// to a tier there isn't.
fn validate_upgrades(
    tree: &TechTree,
    units: &crate::data::UnitDefs,
    buildings: &crate::data::BuildingDefs,
) -> Result<(), String> {
    let upgrade_of = |tech: &crate::data::TechDef| {
        tech.effects.iter().find_map(|effect| match effect {
            TechEffect::UnitUpgrade { unit, tier } => Some((*unit, *tier)),
            _ => None,
        })
    };
    for tech in &tree.techs {
        if let Some((unit, tier)) = upgrade_of(tech) {
            if tier < 2 || tier > units.tiers(unit) {
                return Err(format!(
                    "techs: '{}' upgrades {unit:?} to tier {tier}, which it doesn't have",
                    tech.id
                ));
            }
        }
    }
    for unit in UnitType::ALL {
        let tiers = units.tiers(unit);
        // Its last tier's era is one there is.
        let first_era = units.for_type(unit).map_or(1, |def| def.first_era);
        let last_era = usize::from(first_era) + usize::from(tiers) - 1;
        if last_era > tree.eras.len().max(1) {
            return Err(format!(
                "units: {unit:?} has more tiers than there are eras"
            ));
        }
        let mut before: Option<&str> = None;
        for tier in 2..=tiers {
            let upgrades: Vec<&crate::data::TechDef> = tree
                .techs
                .iter()
                .filter(|tech| upgrade_of(tech) == Some((unit, tier)))
                .collect();
            let [tech] = upgrades[..] else {
                return Err(format!(
                    "techs: {unit:?}'s tier {tier} needs exactly one upgrade, found {}",
                    upgrades.len()
                ));
            };
            let place = buildings.for_type(tech.researched_at);
            if !place.is_some_and(|def| def.researches && def.trains.contains(&unit)) {
                return Err(format!(
                    "techs: '{}' must be researched where {unit:?} is trained",
                    tech.id
                ));
            }
            let era = first_era + tier - 1;
            if tree.age_of_tech(tech).era != era {
                return Err(format!(
                    "techs: '{}' must need an age of era {era}",
                    tech.id
                ));
            }
            if let Some(previous) = before {
                if !tech.requires.iter().any(|id| id == previous) {
                    return Err(format!("techs: '{}' must require '{previous}'", tech.id));
                }
            }
            before = Some(&tech.id);
        }
    }
    Ok(())
}

/// The wonders `player` holds as `entities` show them: finished, and not
/// still assimilating after a capture. Their bonuses count.
pub fn wonders_held(
    entities: &[EntitySnapshot],
    player: PlayerId,
    data: &GameData,
) -> Vec<BuildingType> {
    entities
        .iter()
        .filter(|e| e.owner == Some(player) && e.construction.is_none() && e.assimilating.is_none())
        .filter_map(|e| match e.entity_type {
            EntityType::Building(kind) => Some(kind),
            _ => None,
        })
        .filter(|&kind| {
            data.building_defs
                .for_type(kind)
                .is_some_and(|def| def.is_wonder())
        })
        .collect()
}

/// Per-player modifiers computed from researched techs and wonders held
#[derive(Resource, Default)]
pub struct PlayerModifiers {
    pub modifiers: HashMap<PlayerId, Modifiers>,
    /// The wonders each player holds finished and settled, as of the start
    /// of the tick (`modifiers_system`).
    wonders: HashMap<PlayerId, Vec<BuildingType>>,
    /// Those of a player who has none.
    none: Modifiers,
}

impl PlayerModifiers {
    /// Asked for every unit, every tick: nothing is copied.
    pub fn get(&self, player_id: PlayerId) -> &Modifiers {
        self.modifiers.get(&player_id).unwrap_or(&self.none)
    }

    pub fn get_mut(&mut self, player_id: PlayerId) -> &mut Modifiers {
        self.modifiers.entry(player_id).or_default()
    }

    /// Recalculate a player's modifiers from their research, their age, and
    /// the wonders they were last found holding ([`Self::set_wonders`]).
    pub fn recalculate(
        &mut self,
        player_id: PlayerId,
        researched_techs: &[String],
        current_age: &str,
        rares: &[shared::Rare],
        ruler: Option<&Ruler>,
        data: &GameData,
    ) {
        let wonders = self.wonders(player_id).to_vec();
        *self.get_mut(player_id) =
            Modifiers::compute(researched_techs, current_age, &wonders, rares, ruler, data);
    }

    /// The wonders `player_id` holds, finished and settled.
    pub fn wonders(&self, player_id: PlayerId) -> &[BuildingType] {
        self.wonders.get(&player_id).map_or(&[], Vec::as_slice)
    }

    pub fn set_wonders(&mut self, player_id: PlayerId, wonders: Vec<BuildingType>) {
        self.wonders.insert(player_id, wonders);
    }
}

/// How far a player's borders reach ([`Modifiers::reach`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// Its town centers' border radius, in tiles.
    pub radius: f32,
    /// Tiles a temple pushes its city's border beyond its own push
    /// (religion research).
    pub temple_push: u32,
}

impl Default for Reach {
    fn default() -> Self {
        Self {
            radius: shared::BORDER_RADIUS,
            temple_push: 0,
        }
    }
}

/// Computed modifiers for a single player
#[derive(Debug, Clone, Default)]
pub struct Modifiers {
    /// Gather rate bonus per resource type (percentage, e.g., 10 = +10%)
    pub gather_rate_bonus: HashMap<ResourceType, i32>,
    /// Build speed bonus (percentage)
    pub build_speed_bonus: i32,
    /// Production speed bonus (percentage)
    pub production_speed_bonus: i32,
    /// One bit per completed Library project.
    pub library_projects: u8,
    /// Unit HP bonus (percentage)
    pub unit_hp_bonus: i32,
    /// Unit attack bonus (flat)
    pub unit_attack_bonus: i32,
    /// Extra boost from each city building that boosts a resource (percent).
    pub boost_bonus: HashMap<ResourceType, u32>,
    /// Cities (town centers) allowed beyond [`shared::BASE_CITY_LIMIT`].
    pub city_limit_bonus: u32,
    /// Tiles every border reaches beyond [`shared::BORDER_RADIUS`].
    pub border_bonus: u32,
    /// Extra storage for each resource.
    pub storage_bonus: u32,
    /// Discount on research cost and time (percent, uncapped here; see
    /// [`Modifiers::research_discount`]).
    pub research_discount: u32,
    /// Resources paid to the player every minute, besides what their workers
    /// bring in (a wonder's tribute).
    pub tribute: ResourceBundle,
    /// Hit points a second enemy units on the player's land lose beyond the
    /// usual attrition.
    pub attrition_bonus: u32,
    /// The tier each unit type is at, where research has raised it past the
    /// first ([`Modifiers::tier`]).
    pub unit_tiers: BTreeMap<UnitType, u8>,
    /// Religion: tiles every building that arms its city (a temple) pushes
    /// its border further, beyond its own `border_push`.
    pub city_border_bonus: u32,
    /// Religion: tiles further a town center armed by a temple shoots.
    pub city_range_bonus: u32,
    /// Religion: more hit points for every town center (percent).
    pub city_hp_bonus: u32,
    /// Taxation rate (percent; [`shared::tax_per_minute`]).
    pub tax_percent: u32,
    /// How much more the player's caravans are paid a trip (percent).
    pub trade_bonus: u32,
    /// Hit points a second the player's units heal at home beyond the usual.
    pub healing: u32,
    /// Whether the player's units are spared attrition on others' land.
    pub no_attrition: bool,
    /// Whether the player sees the whole map.
    pub reveals_map: bool,
    /// How much harder each unit type strikes (percent of its attack).
    pub attack_percent: BTreeMap<UnitType, u32>,
    /// Armour each unit type has beyond its own.
    pub armor_bonus: BTreeMap<UnitType, u32>,
    /// How much faster each unit type moves (percent).
    pub speed_percent: BTreeMap<UnitType, u32>,
    /// How much faster the player's land units move while on water (percent).
    pub water_speed_percent: u32,
}

/// A bonus for warships covers both lines. Keep one effect for the leader's
/// description, and keep each line's research and promotions independent.
fn add_unit_bonus(bonuses: &mut BTreeMap<UnitType, u32>, unit: UnitType, amount: u32) {
    *bonuses.entry(unit).or_default() += amount;
    if unit == UnitType::Warship {
        *bonuses.entry(UnitType::HeavyWarship).or_default() += amount;
    }
}

impl Modifiers {
    /// Create default modifiers (no bonuses)
    pub fn new() -> Self {
        Self::default()
    }

    /// Ordinary research without an age or wonders. Library projects need
    /// the player's age as well, so those come through `compute`.
    pub fn from_techs(researched: &[String], tech_tree: &TechTree) -> Self {
        Self::research_in(researched, tech_tree, None)
    }

    fn research_in(researched: &[String], tech_tree: &TechTree, age: Option<&str>) -> Self {
        let mut mods = Self::default();
        for tech in researched.iter().filter_map(|id| tech_tree.get_tech(id)) {
            for effect in &tech.effects {
                mods.apply_effect(effect);
            }
        }
        // Scenarios may supply the list directly. Validate the whole set
        // only once and only for players who already have a project.
        if mods.library_projects != 0
            && !age.is_some_and(|age| tech_tree.projects_unlocked(age, researched))
        {
            mods.library_projects = 0;
        }
        mods
    }

    /// The modifiers of a player who has researched `researched`, is in age
    /// `current_age` (each age up to it adds its effects) and holds the
    /// finished, settled wonders `wonders`, leading `ruler`'s empire (its
    /// bonuses and its leader's).
    pub fn compute(
        researched: &[String],
        current_age: &str,
        wonders: &[BuildingType],
        rares: &[shared::Rare],
        ruler: Option<&Ruler>,
        data: &GameData,
    ) -> Self {
        let mut mods = Self::research_in(researched, &data.tech_tree, Some(current_age));
        for age in data.tech_tree.ages_through(current_age) {
            for effect in &age.effects {
                mods.apply_effect(effect);
            }
        }
        for def in wonders
            .iter()
            .filter_map(|&wonder| data.building_defs.for_type(wonder))
        {
            for effect in &def.effects {
                mods.apply_effect(effect);
            }
        }
        // A rare counts once, however many of its sites are worked.
        let mut held = rares.to_vec();
        held.sort_unstable();
        held.dedup();
        for def in held.iter().filter_map(|&rare| data.rares.get(rare)) {
            for effect in &def.effects {
                mods.apply_effect(effect);
            }
        }
        for effect in ruler
            .into_iter()
            .flat_map(|ruler| data.empires.effects_of(ruler))
        {
            mods.apply_effect(effect);
        }
        mods
    }

    /// A player's modifiers as a snapshot shows them: their research, their
    /// age, and the wonders they hold ([`wonders_held`]).
    pub fn of_snapshot(
        player: &PlayerSnapshot,
        entities: &[EntitySnapshot],
        data: &GameData,
    ) -> Self {
        let wonders = wonders_held(entities, player.id, data);
        Self::compute(
            &player.researched_techs,
            &player.current_age.0,
            &wonders,
            &player.rares,
            player.ruler.as_ref(),
            data,
        )
    }

    /// Research's discount, in percent, up to the most allowed.
    pub fn research_discount(&self) -> u32 {
        self.research_discount
            .min(crate::data::tech_data::MAX_RESEARCH_DISCOUNT)
    }

    /// How many cities (town centers) the player may have.
    pub fn city_limit(&self) -> u32 {
        shared::BASE_CITY_LIMIT + self.city_limit_bonus
    }

    /// How far each of the player's town centers claims land, in tiles.
    pub fn border_radius(&self) -> f32 {
        shared::BORDER_RADIUS + self.border_bonus as f32
    }

    /// How far this player's borders reach, for working claims out.
    pub fn reach(&self) -> Reach {
        Reach {
            radius: self.border_radius(),
            temple_push: self.city_border_bonus,
        }
    }

    /// The tier a unit type is at (1 until researched further).
    pub fn tier(&self, unit: UnitType) -> u8 {
        self.unit_tiers.get(&unit).copied().unwrap_or(1)
    }

    /// The extra boost from a city building that boosts `resource`.
    pub fn boost_bonus(&self, resource: ResourceType) -> u32 {
        self.boost_bonus.get(&resource).copied().unwrap_or(0)
    }

    /// Apply a tech effect to these modifiers
    pub fn apply_effect(&mut self, effect: &TechEffect) {
        match effect {
            TechEffect::GatherRateBonus { resource, percent } => {
                *self.gather_rate_bonus.entry(*resource).or_insert(0) += percent;
            }
            TechEffect::BuildSpeedBonus { percent } => {
                self.build_speed_bonus += percent;
            }
            TechEffect::ProductionSpeedBonus { percent } => {
                self.production_speed_bonus += percent;
            }
            TechEffect::UnitHpBonus { percent } => {
                self.unit_hp_bonus += percent;
            }
            TechEffect::UnitAttackBonus { amount } => {
                self.unit_attack_bonus += amount;
            }
            TechEffect::BoostBonus { resource, percent } => {
                *self.boost_bonus.entry(*resource).or_insert(0) += percent;
            }
            TechEffect::CityLimitBonus { amount } => self.city_limit_bonus += amount,
            TechEffect::BorderBonus { tiles } => self.border_bonus += tiles,
            TechEffect::StorageBonus { amount } => self.storage_bonus += amount,
            TechEffect::ResearchDiscount { percent } => self.research_discount += percent,
            TechEffect::Tribute {
                resource,
                per_minute,
            } => {
                let more = self.tribute.get(*resource) + per_minute;
                self.tribute.set(*resource, more);
            }
            TechEffect::AttritionBonus { per_second } => self.attrition_bonus += per_second,
            TechEffect::CityDefenceBonus {
                border,
                range,
                hp_percent,
            } => {
                self.city_border_bonus += border;
                self.city_range_bonus += range;
                self.city_hp_bonus += hp_percent;
            }
            TechEffect::Taxation { percent } => self.tax_percent += percent,
            TechEffect::TradeBonus { percent } => self.trade_bonus += percent,
            TechEffect::Healing { per_second } => self.healing += per_second,
            TechEffect::NoAttrition => self.no_attrition = true,
            TechEffect::RevealMap => self.reveals_map = true,
            TechEffect::AttackBonus { unit, percent } => {
                add_unit_bonus(&mut self.attack_percent, *unit, *percent);
            }
            TechEffect::ArmorBonus { unit, amount } => {
                add_unit_bonus(&mut self.armor_bonus, *unit, *amount);
            }
            TechEffect::SpeedBonus { unit, percent } => {
                add_unit_bonus(&mut self.speed_percent, *unit, *percent);
            }
            TechEffect::Project(project) => self.library_projects |= 1 << (*project as u8),
            TechEffect::WaterSpeed { percent } => self.water_speed_percent += percent,
            TechEffect::UnitUpgrade { unit, tier } => {
                let at = self.unit_tiers.entry(*unit).or_insert(1);
                *at = (*at).max(*tier);
            }
            // The building's own doing (`production_system`).
            TechEffect::FreeUnit { .. } => {}
            // Raises the cap once, when researched (`production_system`).
            TechEffect::PopulationCapBonus { .. } => {}
            TechEffect::UnlockUnit { .. } | TechEffect::UnlockBuilding { .. } => {
                // Handled elsewhere (unlock tracking)
            }
        }
    }

    /// The attack bonus a `unit` of `attack` strikes with: the flat bonus
    /// every unit has, and its type's share of its own attack, to the
    /// nearest point (10% of a Hoplite's 6 is 1).
    pub fn attack_bonus(&self, unit: UnitType, attack: u32) -> i32 {
        let percent = self.attack_percent.get(&unit).copied().unwrap_or(0);
        let share = (u64::from(attack) * u64::from(percent) + 50) / 100;
        self.unit_attack_bonus
            .saturating_add(i32::try_from(share).unwrap_or(i32::MAX))
    }

    /// Armour a `unit` has beyond its own.
    pub fn armor(&self, unit: UnitType) -> u32 {
        self.armor_bonus.get(&unit).copied().unwrap_or(0)
    }

    /// Whether something makes `unit` stronger or faster than others of its
    /// tier: its empire or its leader.
    pub fn strengthens(&self, unit: UnitType) -> bool {
        let has = |bonuses: &BTreeMap<UnitType, u32>| bonuses.get(&unit).is_some_and(|&b| b > 0);
        has(&self.attack_percent) || has(&self.armor_bonus) || has(&self.speed_percent)
    }

    /// How fast a `unit` whose own speed is `speed` moves.
    pub fn speed(&self, unit: UnitType, speed: f32) -> f32 {
        Self::faster(speed, self.speed_percent.get(&unit).copied().unwrap_or(0))
    }

    /// How fast a land unit moves while it is on the water: its own speed,
    /// then the holder's [`Self::water_speed_percent`].
    pub fn speed_on_water(&self, unit: UnitType, speed: f32) -> f32 {
        Self::faster(self.speed(unit, speed), self.water_speed_percent)
    }

    fn faster(speed: f32, percent: u32) -> f32 {
        match percent {
            0 => speed,
            percent => speed * (100 + percent) as f32 / 100.0,
        }
    }

    pub fn has_project(&self, project: LibraryProject) -> bool {
        self.library_projects & (1 << project as u8) != 0
    }

    /// Damage to a building from a bomb or missile, before the city floor.
    pub fn incoming_strike(&self, damage: u32, hostile: bool) -> u32 {
        if hostile && self.has_project(LibraryProject::StrategicShield) {
            damage.div_ceil(4)
        } else {
            damage
        }
    }

    /// Training progress per tick, in hundredths. Automation doubles
    /// the rate after Military research and empire bonuses.
    pub fn training_rate(&self) -> u32 {
        let rate = 100 + self.production_speed_bonus.max(0) as u32;
        if self.has_project(LibraryProject::Automation) {
            rate * 2
        } else {
            rate
        }
    }

    /// A scholar makes only ten thousandths a tick. Spread the extra
    /// quarters over four ticks so even a single scholar gains 25%.
    pub fn worker_output(&self, milli: u32, tick: u64) -> u32 {
        if self.has_project(LibraryProject::GlobalProsperity) {
            milli + (milli + (tick % 4) as u32) / 4
        } else {
            milli
        }
    }

    /// The steady rate, without the small variations between ticks.
    pub fn worker_income(&self, milli: u64, ticks_per_minute: u64) -> u32 {
        let scale = if self.has_project(LibraryProject::GlobalProsperity) {
            5
        } else {
            4
        };
        (milli * ticks_per_minute * scale / 4000) as u32
    }

    /// Get the gather rate multiplier for a resource (1.0 = normal, 1.1 = +10%)
    pub fn gather_rate_multiplier(&self, resource: ResourceType) -> f32 {
        let bonus = self.gather_rate_bonus.get(&resource).copied().unwrap_or(0);
        1.0 + (bonus as f32 / 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::UnitType;

    #[test]
    fn embedded_data_loads() {
        let data =
            GameData::load(TECHS_ROE, UNITS_ROE, BUILDINGS_ROE).expect("embedded .roe files parse");
        for unit_type in UnitType::ALL {
            assert!(data.unit_defs.for_type(unit_type).is_some());
        }
        for building_type in shared::BuildingType::ALL {
            assert!(data.building_defs.for_type(building_type).is_some());
        }
        assert!(data.tech_tree.get_age("ancient_age").is_some());
        assert!(data.tech_tree.get_tech("science_1").is_some());
        // Every tech's prerequisites and age exist, and it is researched at
        // a building that researches.
        for tech in &data.tech_tree.techs {
            for required in &tech.requires {
                assert!(data.tech_tree.get_tech(required).is_some(), "{required}");
            }
            if let Some(age) = &tech.required_age {
                assert!(data.tech_tree.get_age(age).is_some(), "{age}");
            }
            let at = data.building_defs.for_type(tech.researched_at);
            assert!(at.is_some_and(|def| def.researches), "{}", tech.id);
        }
        for age in &data.tech_tree.ages {
            let at = data.building_defs.for_type(age.researched_at);
            assert!(at.is_some_and(|def| def.researches), "{}", age.id);
        }
    }

    #[test]
    fn some_buildings_are_unlocked_by_library_research() {
        use shared::BuildingType::*;
        let data = GameData::embedded();
        let unlock = |building| {
            data.building_defs
                .for_type(building)
                .unwrap()
                .unlocked_by
                .clone()
        };
        // The basics are there from the start.
        for building in [
            TownCenter, Farm, LumberCamp, Mine, Barracks, Library, Dockyard,
        ] {
            assert_eq!(unlock(building), None, "{building:?}");
        }
        assert_eq!(unlock(Granary).as_deref(), Some("commerce_1"));
        assert_eq!(unlock(University).as_deref(), Some("science_1"));
        assert_eq!(unlock(Stable).as_deref(), Some("military_1"));
        assert_eq!(unlock(MissileSilo).as_deref(), Some("military_7"));
        assert_eq!(unlock(SiegeFactory).as_deref(), Some("military_2"));
        let commerce: Vec<_> = data
            .unlocked_by("commerce_1")
            .iter()
            .map(|def| def.building_type)
            .collect();
        assert_eq!(commerce, vec![Granary, LumberMill, Smelter]);
        // Locked until researched.
        let granary = data.building_defs.for_type(Granary).unwrap();
        assert_eq!(granary.locked_for(&[]), Some("commerce_1"));
        assert_eq!(granary.locked_for(&["commerce_1".to_owned()]), None);
    }

    #[test]
    fn an_unlock_must_name_a_technology_researched_somewhere_unlocked() {
        let unknown = BUILDINGS_ROE.replacen(
            "unlocked_by: Some(\"commerce_1\")",
            "unlocked_by: Some(\"alchemy\")",
            1,
        );
        let err = GameData::load(TECHS_ROE, UNITS_ROE, &unknown)
            .err()
            .unwrap();
        assert!(err.contains("alchemy"), "{err}");
        // A library that research at a library would unlock: never.
        let circular = BUILDINGS_ROE.replacen(
            "            building_type: Library,\n",
            "            building_type: Library,\n            unlocked_by: Some(\"science_1\"),\n",
            1,
        );
        assert_ne!(circular, BUILDINGS_ROE);
        assert!(GameData::load(TECHS_ROE, UNITS_ROE, &circular).is_err());
    }

    #[test]
    fn a_requirement_asks_for_something_a_player_can_have_by_then() {
        use shared::{BuildingType::*, Requirement};
        let data = GameData::embedded();
        let requires = |building| &data.building_defs.for_type(building).unwrap().requires;
        // Ten wonders have requirements, and five other buildings.
        assert_eq!(
            requires(GreatLibrary).as_slice(),
            [Requirement::CitiesWith {
                building: Library,
                cities: 2
            }]
        );
        assert_eq!(requires(HangingGardens).len(), 2);
        let with: Vec<_> = data
            .building_defs
            .buildings
            .iter()
            .filter(|def| !def.requires.is_empty())
            .map(|def| def.building_type)
            .collect();
        assert_eq!(
            with,
            [
                Refinery,
                Stable,
                SiegeFactory,
                Castle,
                Airfield,
                HangingGardens,
                GreatLibrary,
                TerracottaArmy,
                GreatWall,
                HagiaSophia,
                GrandBazaar,
                RoyalObservatory,
                EiffelTower,
                Kremlin,
                HadronCollider
            ]
        );
        // What a player opens a match with asks for nothing, nor does what
        // the tutorial has them build.
        for kind in [
            TownCenter, Farm, LumberCamp, Mine, Barracks, Library, Dockyard,
        ] {
            assert!(requires(kind).is_empty(), "{kind:?}");
        }

        let refused = |from: &str, to: &str| {
            let changed = BUILDINGS_ROE.replacen(from, to, 1);
            assert_ne!(changed, BUILDINGS_ROE, "{from}");
            GameData::load(TECHS_ROE, UNITS_ROE, &changed).err()
        };
        // A castle opens in the Medieval Age: too late for a Classical wonder.
        let late = refused(
            "CitiesWith(building: Library, cities: 2)",
            "CitiesWith(building: Castle, cities: 2)",
        )
        .unwrap();
        assert!(late.contains("later age"), "{late}");
        // None of something, another wonder, or itself: nobody can meet it.
        for (from, to) in [
            ("Soldiers(count: 20)", "Soldiers(count: 0)"),
            (
                "CitiesWith(building: Library, cities: 2)",
                "Buildings(building: Colossus, count: 1)",
            ),
            (
                "CitiesWith(building: Library, cities: 2)",
                "Buildings(building: GreatLibrary, count: 1)",
            ),
            (
                "Buildings(building: Wall, count: 40)",
                "Buildings(building: Gate, count: 4)",
            ),
        ] {
            let err = refused(from, to).unwrap();
            assert!(err.contains("nobody can meet"), "{to}: {err}");
        }
    }

    #[test]
    fn requirements_never_go_round_in_a_circle() {
        // A stable that requires a siege factory, which requires a stable.
        let barracks = "requires: [Buildings(building: Barracks, count: 1)]";
        let circular = BUILDINGS_ROE
            .replacen(
                barracks,
                "requires: [Buildings(building: SiegeFactory, count: 1)]",
                1,
            )
            .replacen(
                barracks,
                "requires: [Buildings(building: Stable, count: 1)]",
                1,
            );
        assert_ne!(circular, BUILDINGS_ROE);
        let err = GameData::load(TECHS_ROE, UNITS_ROE, &circular).unwrap_err();
        assert!(err.contains("itself"), "{err}");
    }

    #[test]
    fn units_a_building_requires_are_trained_by_its_age() {
        // Scholars come from a university, which opens with research and
        // no age: the Royal Observatory's are in time.
        let data = GameData::embedded();
        assert!(data
            .building_defs
            .for_type(shared::BuildingType::RoyalObservatory)
            .unwrap()
            .requires
            .contains(&shared::Requirement::Units {
                unit: shared::UnitType::Scholar,
                count: 8
            }));
        // A unit no building trains can't be asked for.
        let changed = BUILDINGS_ROE.replacen(
            "Units(unit: Scholar, count: 8)",
            "Units(unit: Merchant, count: 8)",
            1,
        );
        let changed = changed.replacen("trains: [Caravan, Merchant]", "trains: [Caravan]", 1);
        let err = GameData::load(TECHS_ROE, UNITS_ROE, &changed).unwrap_err();
        assert!(err.contains("nothing trains"), "{err}");
    }

    #[test]
    fn each_line_is_a_ladder_at_one_building() {
        let tree = GameData::embedded().tech_tree;
        let mut lines: Vec<&str> = tree
            .techs
            .iter()
            .filter_map(|t| t.line.as_deref())
            .collect();
        lines.dedup();
        for line in lines {
            let levels: Vec<_> = tree
                .techs
                .iter()
                .filter(|t| t.line.as_deref() == Some(line))
                .collect();
            assert!(levels.len() >= 2, "{line}");
            assert!(levels[0].requires.is_empty(), "{line}");
            for pair in levels.windows(2) {
                assert_eq!(pair[1].requires, [pair[0].id.clone()], "{line}");
                assert_eq!(pair[1].researched_at, pair[0].researched_at, "{line}");
            }
        }
        // Each city building has upgrades to research, and the library
        // has its four lines.
        for building in [
            shared::BuildingType::Granary,
            shared::BuildingType::LumberMill,
            shared::BuildingType::Smelter,
        ] {
            assert_eq!(tree.offered_at(building, &[]).len(), 1, "{building:?}");
        }
        let library = tree.offered_at(shared::BuildingType::Library, &[]);
        let lines: Vec<_> = library.iter().filter_map(|t| t.line.as_deref()).collect();
        assert_eq!(lines, ["military", "civic", "commerce", "science"]);
    }

    #[test]
    fn modifiers_add_up_what_was_researched() {
        let tree = GameData::embedded().tech_tree;
        let done: Vec<String> = ["civic_1", "civic_2", "commerce_1", "granary_1", "granary_2"]
            .map(String::from)
            .into();
        let mods = Modifiers::from_techs(&done, &tree);
        assert_eq!(mods.city_limit(), shared::BASE_CITY_LIMIT + 2);
        assert_eq!(mods.border_radius(), shared::BORDER_RADIUS + 4.0);
        assert_eq!(mods.storage_bonus, 200);
        assert_eq!(mods.boost_bonus(ResourceType::Food), 50);
        assert_eq!(mods.boost_bonus(ResourceType::Wood), 0);
    }

    #[test]
    fn eight_ages_in_four_eras_each_needing_two_of_the_last_ages_research() {
        let tree = GameData::embedded().tech_tree;
        let ids: Vec<&str> = tree.ages.iter().map(|age| age.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ancient_age",
                "classical_age",
                "medieval_age",
                "gunpowder_age",
                "enlightenment_age",
                "industrial_age",
                "modern_age",
                "information_age",
            ]
        );
        let eras: Vec<u8> = tree.ages.iter().map(|age| age.era).collect();
        assert_eq!(eras, [1, 1, 2, 2, 3, 3, 4, 4]);
        assert_eq!(tree.eras.len(), 4);
        // Today's art is the Middle Ages' look; the others add their key.
        assert_eq!(tree.era(2).and_then(|era| era.art.as_deref()), None);
        assert_eq!(
            tree.era(3).and_then(|era| era.art.as_deref()),
            Some("industrial")
        );
        assert_eq!(tree.first_age().id, "ancient_age");
        assert_eq!(
            tree.next_age("ancient_age").map(|age| age.id.as_str()),
            Some("classical_age")
        );
        assert!(tree.next_age("information_age").is_none());
        for age in tree.ages.iter().skip(1) {
            assert_eq!(age.needs_research, 3, "{}", age.id);
        }
    }

    #[test]
    fn each_age_fits_what_a_town_center_stores_in_the_age_before() {
        let data = GameData::embedded();
        let tree = &data.tech_tree;
        let town = data
            .building_defs
            .for_type(shared::BuildingType::TownCenter)
            .unwrap()
            .storage;
        for age in tree.ages.iter().skip(1) {
            let before = tree.age_before(age).unwrap();
            let mods = Modifiers::compute(&[], &before.id, &[], &[], None, &data);
            let mut room = town;
            room.add(&ResourceBundle::splat(mods.storage_bonus));
            for resource in ResourceType::ALL {
                assert!(
                    age.cost.get(resource) <= room.get(resource),
                    "{} costs {} {resource:?}, but {} stores {}",
                    age.id,
                    age.cost.get(resource),
                    before.id,
                    room.get(resource)
                );
            }
        }
    }

    #[test]
    fn every_wonders_price_fits_what_one_city_stores_in_its_age() {
        use shared::BuildingType as B;
        let data = GameData::embedded();
        let defs = &data.building_defs;
        let stored = |kind: B| defs.for_type(kind).unwrap().storage;
        // A town center, and each resource's one storehouse.
        let mut city = stored(B::TownCenter);
        for (resource, house) in [
            (ResourceType::Food, B::Granary),
            (ResourceType::Wood, B::LumberMill),
            (ResourceType::Stone, B::Smelter),
            (ResourceType::Gold, B::Market),
            (ResourceType::Knowledge, B::University),
            (ResourceType::Oil, B::OilWell),
        ] {
            let more = city.get(resource) + stored(house).get(resource);
            city.set(resource, more);
        }
        for def in defs.buildings.iter().filter(|d| d.is_wonder()) {
            let age = def
                .required_age
                .as_deref()
                .expect("a wonder waits for an age");
            // The ages' storage, but no research and no other wonder.
            let mods = Modifiers::compute(&[], age, &[], &[], None, &data);
            let mut room = city;
            room.add(&ResourceBundle::splat(mods.storage_bonus));
            for resource in ResourceType::ALL {
                assert!(
                    def.cost.get(resource) <= room.get(resource),
                    "{} costs {} {resource:?}, but a city in {age} stores {}",
                    def.name,
                    def.cost.get(resource),
                    room.get(resource)
                );
            }
        }
    }

    #[test]
    fn every_age_from_the_second_on_has_a_wonder() {
        let data = GameData::embedded();
        for age in data.tech_tree.ages.iter().skip(1) {
            assert!(
                data.building_defs
                    .buildings
                    .iter()
                    .any(|d| d.is_wonder() && d.required_age.as_deref() == Some(age.id.as_str())),
                "no wonder in {}",
                age.id
            );
        }
    }

    #[test]
    fn the_librarys_lines_have_a_level_per_age() {
        let tree = GameData::embedded().tech_tree;
        for line in ["military", "civic", "commerce", "science"] {
            let levels: Vec<_> = tree
                .techs
                .iter()
                .filter(|t| t.line.as_deref() == Some(line))
                .collect();
            assert_eq!(levels.len(), tree.ages.len(), "{line}");
            for (level, tech) in levels.iter().enumerate() {
                assert_eq!(
                    tree.age_of_tech(tech).order as usize,
                    level + 1,
                    "{}",
                    tech.id
                );
            }
        }
    }

    #[test]
    fn any_three_current_tracks_unlock_the_next_age() {
        let tree = GameData::embedded().tech_tree;
        for next in tree.ages.iter().skip(1) {
            let before = tree.age_before(next).unwrap();
            let tracks: Vec<_> = tree.library_tracks_in(&before.id).collect();
            assert_eq!(tracks.len(), 4);
            for skip in &tracks {
                // An earlier level, even if completed late, earns no credit here.
                let mut done: Vec<_> = tree
                    .techs
                    .iter()
                    .filter(|t| tree.age_of_tech(t).order < before.order)
                    .map(|t| t.id.clone())
                    .collect();
                for (n, tech) in tracks.iter().filter(|t| t.id != skip.id).enumerate() {
                    assert_eq!(tree.researched_in(&before.id, &done), n as u32);
                    assert!(tree.advance_needs(&before.id, next, &done).is_some());
                    assert!(tree.can_research(&tech.id, &before.id, &done));
                    done.push(tech.id.clone());
                }
                assert_eq!(tree.advance_needs(&before.id, next, &done), None);
                assert!(tree.can_research(&skip.id, &next.id, &done));
            }
        }
    }

    #[test]
    fn only_distinct_library_tracks_count_for_advancement() {
        let mut tree = GameData::embedded().tech_tree;
        let done = [
            "military_2",
            "science_2",
            "science_2",
            "granary_1",
            "masonry",
            "tools",
        ]
        .map(String::from);
        for id in ["masonry", "tools"] {
            assert_eq!(tree.researched_at(id), Some(BuildingType::TownCenter));
        }
        let medieval = tree.get_age("medieval_age").unwrap();
        assert_eq!(
            tree.advance_needs("classical_age", medieval, &done)
                .as_deref(),
            Some("Complete 3 of 4 Classical Age tracks (2 done)")
        );
        // Even a standalone upgrade offered at a Library isn't a track.
        tree.techs
            .iter_mut()
            .find(|t| t.id == "tools")
            .unwrap()
            .researched_at = BuildingType::Library;
        assert_eq!(tree.researched_in("classical_age", &done), 2);
    }

    #[test]
    fn every_tier_past_the_first_has_one_upgrade_where_the_unit_is_trained() {
        let data = GameData::embedded();
        // One for each era from the one it begins in: aircraft in the third.
        for unit in UnitType::MILITARY.iter().chain(&[UnitType::Scout]) {
            let first = data.unit_defs.for_type(*unit).unwrap().first_era;
            assert_eq!(
                first,
                if *unit == UnitType::Squadron { 3 } else { 1 },
                "{unit:?}"
            );
            assert_eq!(data.unit_defs.tiers(*unit), 5 - first, "{unit:?}");
        }
        for unit in [UnitType::Citizen, UnitType::Scholar, UnitType::FishingBoat] {
            assert_eq!(data.unit_defs.tiers(unit), 1, "{unit:?}");
        }
        let mods = Modifiers::from_techs(
            &["infantry_2".to_owned(), "infantry_3".to_owned()],
            &data.tech_tree,
        );
        assert_eq!(mods.tier(UnitType::Infantry), 3);
        assert_eq!(mods.tier(UnitType::Archer), 1);
        // Two upgrades to one tier, and none to the next: refused.
        let doubled = TECHS_ROE.replacen(
            "UnitUpgrade(unit: Infantry, tier: 3)",
            "UnitUpgrade(unit: Infantry, tier: 2)",
            1,
        );
        assert!(GameData::load(&doubled, UNITS_ROE, BUILDINGS_ROE).is_err());
        // Researched somewhere that doesn't train it: refused.
        let elsewhere = TECHS_ROE.replacen(
            "researched_at: Barracks,\n            line: Some(\"infantry\")",
            "researched_at: Stable,\n            line: Some(\"infantry\")",
            1,
        );
        assert_ne!(elsewhere, TECHS_ROE);
        assert!(GameData::load(&elsewhere, UNITS_ROE, BUILDINGS_ROE).is_err());
    }

    #[test]
    fn aircraft_wait_for_their_era_and_for_somewhere_to_live() {
        let refused = |from: &str, to: &str| {
            let changed = BUILDINGS_ROE.replacen(from, to, 1);
            assert_ne!(changed, BUILDINGS_ROE, "{from}");
            GameData::load(TECHS_ROE, UNITS_ROE, &changed).err()
        };
        // Trained in the Ancient Age, or with nowhere to come home to.
        let early = refused("trains: [Infantry,", "trains: [Squadron, Infantry,").unwrap();
        assert!(early.contains("before its era"), "{early}");
        let homeless = refused("squadrons: 3,", "").unwrap();
        assert!(homeless.contains("no room"), "{homeless}");
        // Guns that better with no age, or one there isn't.
        let guns = "from_age: Some(\"modern_age\"), ";
        assert!(refused(guns, "").is_some());
        assert!(refused(guns, "from_age: Some(\"jet_age\"), ").is_some());

        // The Anti-Air Gun's, from age to age.
        let data = GameData::embedded();
        let def = data
            .building_defs
            .for_type(shared::BuildingType::AntiAirGun)
            .unwrap();
        let in_age = |age: &str| {
            def.anti_air_for(|needed| data.tech_tree.age_reached(age, needed))
                .unwrap()
        };
        assert_eq!(in_age("industrial_age"), &def.anti_air[0]);
        assert_eq!(in_age("information_age"), &def.anti_air[1]);
    }

    #[test]
    fn an_ages_effects_count_from_that_age_on() {
        let data = GameData::embedded();
        let first = Modifiers::compute(&[], "ancient_age", &[], &[], None, &data);
        let third = Modifiers::compute(&[], "medieval_age", &[], &[], None, &data);
        assert_eq!(first.storage_bonus, 0);
        let expected: u32 = data
            .tech_tree
            .ages_through("medieval_age")
            .iter()
            .flat_map(|age| &age.effects)
            .map(|effect| match effect {
                TechEffect::StorageBonus { amount } => *amount,
                _ => 0,
            })
            .sum();
        assert!(expected > 0);
        assert_eq!(third.storage_bonus, expected);
    }

    #[test]
    fn badly_made_ages_are_refused() {
        let refused = |from: &str, to: &str| {
            let techs = TECHS_ROE.replacen(from, to, 1);
            assert_ne!(techs, TECHS_ROE, "{from}");
            GameData::load(&techs, UNITS_ROE, BUILDINGS_ROE).is_err()
        };
        // Out of order.
        assert!(refused("order: 2,", "order: 5,"));
        // An era skipped.
        assert!(refused(
            "order: 3,\n            era: 2,",
            "order: 3,\n            era: 3,"
        ));
        // An effect an age can't have.
        assert!(refused(
            "effects: [StorageBonus(amount: 100)]",
            "effects: [PopulationCapBonus(amount: 100)]"
        ));
        // More research than the age before offers.
        assert!(refused("needs_research: 3,", "needs_research: 5,"));
        // A second level of the same track cannot count as another choice.
        assert!(refused(
            r#"line: Some("civic")"#,
            r#"line: Some("military")"#
        ));
        // Not requiring the age before.
        assert!(refused(
            "requires: Some(\"ancient_age\")",
            "requires: Some(\"medieval_age\")"
        ));
    }
}
