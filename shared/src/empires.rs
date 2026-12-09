//! Empire and leader definitions (`assets/data/empires/*.roe`).
//!
//! An empire gives its players a look (its [`Culture`]), city names, a
//! little more to start with and bonuses for the whole match; its leader
//! gives two more. Bonuses are [`Effect`]s, as a technology's or a wonder's
//! are, and the sim adds them to each player's modifiers. Unique units and
//! buildings are in the data but not yet in the game.

use serde::{Deserialize, Serialize};

use crate::commands::{BuildingType, UnitType};
use crate::effects::Effect;
use crate::ids::{EmpireId, LeaderId};
use crate::resources::{ResourceBundle, ResourceType};

/// The empire a player leads, and as which leader.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Ruler {
    pub empire: EmpireId,
    pub leader: LeaderId,
}

/// The look an empire's buildings and citizens share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Culture {
    /// Timber framing, steep tiled roofs (British, French, Russian).
    #[default]
    European,
    /// Pale stone, columns, low terracotta roofs (Roman, Greek, Spanish).
    Mediterranean,
    /// Lacquered timber, curved tiled roofs with upturned eaves (Chinese,
    /// Japanese, Korean).
    Asian,
}

impl Culture {
    pub const ALL: [Culture; 3] = [Culture::European, Culture::Mediterranean, Culture::Asian];

    /// Name used in art file names.
    pub fn key(self) -> &'static str {
        match self {
            Culture::European => "european",
            Culture::Mediterranean => "mediterranean",
            Culture::Asian => "asian",
        }
    }
}

/// Definition of an empire/civilization
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmpireDef {
    /// Unique identifier for this empire
    pub id: EmpireId,
    /// Display name
    pub name: String,
    /// Brief description of the empire's playstyle
    pub description: String,
    /// Theme/focus (e.g., "Infantry, Engineering")
    pub theme: String,
    /// Architectural and costume style of its buildings and citizens.
    pub culture: Culture,
    /// Available leaders for this empire (1-2)
    pub leaders: Vec<LeaderDef>,
    /// What the empire's players have for the whole match.
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// What its players start with on top of everyone's stock.
    #[serde(default)]
    pub starting_resources: ResourceBundle,
    /// Unique units: in the data, not yet in the game.
    #[serde(default)]
    pub unique_units: Vec<UniqueUnitDef>,
    /// Unique buildings: in the data, not yet in the game.
    #[serde(default)]
    pub unique_buildings: Vec<UniqueBuildingDef>,
    /// Cities that were the empire's capital at some time: its first city
    /// takes one of these names.
    #[serde(default)]
    pub capitals: Vec<String>,
    /// Other cities of the empire: each city founded after the first takes
    /// one of these names.
    #[serde(default)]
    pub cities: Vec<String>,
}

impl Default for EmpireDef {
    fn default() -> Self {
        Self {
            id: EmpireId::new("default"),
            name: "Default Empire".to_string(),
            description: "A basic empire with no special bonuses.".to_string(),
            theme: "Balanced".to_string(),
            culture: Culture::default(),
            leaders: vec![],
            effects: vec![],
            starting_resources: ResourceBundle::default(),
            unique_units: vec![],
            unique_buildings: vec![],
            capitals: vec![],
            cities: vec![],
        }
    }
}

/// Definition of a leader
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderDef {
    /// Unique identifier for this leader
    pub id: LeaderId,
    /// Display name
    pub name: String,
    /// Title (e.g., "The Conqueror", "The Wise")
    pub title: String,
    /// Brief description of the leader's bonuses
    pub description: String,
    /// What the leader's player has for the whole match, on top of the
    /// empire's.
    #[serde(default)]
    pub effects: Vec<Effect>,
}

impl Default for LeaderDef {
    fn default() -> Self {
        Self {
            id: LeaderId::new("default"),
            name: "Default Leader".to_string(),
            title: "".to_string(),
            description: "A basic leader with no special bonuses.".to_string(),
            effects: vec![],
        }
    }
}

/// Unique unit that an empire can build
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueUnitDef {
    /// Identifier for this unique unit
    pub id: String,
    /// Display name
    pub name: String,
    /// Which standard unit this replaces (if any)
    pub replaces: Option<UnitType>,
    /// Base stats for this unit
    pub stats: UniqueUnitStats,
    /// Cost to produce
    pub cost: ResourceBundle,
    /// Training time in ticks
    pub train_time: u32,
    /// Description of what makes this unit special
    pub description: String,
}

/// Stats for a unique unit
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueUnitStats {
    pub health: u32,
    pub attack: i32,
    pub defense: i32,
    pub speed: f32,
    pub range: f32,
    /// Unit category for bonus calculations
    pub category: UnitCategory,
}

impl Default for UniqueUnitStats {
    fn default() -> Self {
        Self {
            health: 50,
            attack: 5,
            defense: 2,
            speed: 3.0,
            range: 1.0,
            category: UnitCategory::Infantry,
        }
    }
}

/// Categories of units for bonus calculations
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitCategory {
    Infantry,
    Cavalry,
    Ranged,
    Siege,
    Naval,
    Citizen,
}

/// Unique building that an empire can construct
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UniqueBuildingDef {
    /// Identifier for this unique building
    pub id: String,
    /// Display name
    pub name: String,
    /// Which standard building this replaces (if any)
    pub replaces: Option<BuildingType>,
    /// Cost to construct
    pub cost: ResourceBundle,
    /// Build time in ticks
    pub build_time: u32,
    /// Description of what makes this building special
    pub description: String,
    /// Special effects this building provides
    #[serde(default)]
    pub effects: Vec<BuildingEffect>,
}

/// Special effects that a unique building can provide
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum BuildingEffect {
    /// Increase population cap
    PopulationBonus(i32),
    /// Generate resources per tick
    ResourceGeneration(ResourceType, f32),
    /// Bonus to research speed
    ResearchSpeedBonus(f32),
    /// Bonus to unit training speed
    TrainingSpeedBonus(f32),
    /// Heal nearby units
    HealingAura(f32),
    /// Increase attack of nearby units
    AttackAura(i32),
}

/// Player's empire and leader selection for game setup
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSetup {
    pub empire: EmpireId,
    pub leader: LeaderId,
}

impl PlayerSetup {
    pub fn new(empire: impl Into<EmpireId>, leader: impl Into<LeaderId>) -> Self {
        Self {
            empire: empire.into(),
            leader: leader.into(),
        }
    }
}
