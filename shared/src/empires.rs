//! Empire and leader definitions (`assets/data/empires/*.roe`).
//!
//! An empire gives its players a look (its [`Culture`]), city names, a
//! little more to start with and bonuses for the whole match; its leader
//! gives two more. Bonuses are [`Effect`]s, as a technology's or a wonder's
//! are, and the sim adds them to each player's modifiers. A signature unit replaces
//! one tier of a military line. Unique buildings are still unused.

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

/// The field rig, card portrait and wiki illustration share one key.
/// Read from empire data. Never sent on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SignatureArt {
    Legionary,
    Hoplite,
    Samurai,
    Tercio,
    Longbowman,
    ChuKoNu,
    Streltsy,
    Gendarme,
    TurtleShip,
    Bersagliere,
    Evzone,
    LegionGunner,
    Churchill,
    T34,
    Type63,
    K9,
    Churruca,
    Yamato,
}

impl SignatureArt {
    pub const ALL: [Self; 18] = [
        Self::Legionary,
        Self::Hoplite,
        Self::Samurai,
        Self::Tercio,
        Self::Longbowman,
        Self::ChuKoNu,
        Self::Streltsy,
        Self::Gendarme,
        Self::TurtleShip,
        Self::Bersagliere,
        Self::Evzone,
        Self::LegionGunner,
        Self::Churchill,
        Self::T34,
        Self::Type63,
        Self::K9,
        Self::Churruca,
        Self::Yamato,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Legionary => "infantry_romans",
            Self::Hoplite => "infantry_greeks",
            Self::Samurai => "infantry_japanese",
            Self::Tercio => "infantry_spanish",
            Self::Longbowman => "archer_british",
            Self::ChuKoNu => "archer_chinese",
            Self::Streltsy => "archer_russians",
            Self::Gendarme => "cavalry_french",
            Self::TurtleShip => "warship_koreans",
            Self::Bersagliere => "infantry_bersagliere",
            Self::Evzone => "infantry_evzone",
            Self::LegionGunner => "archer_legion_gunner",
            Self::Churchill => "cavalry_churchill",
            Self::T34 => "cavalry_t34",
            Self::Type63 => "catapult_type63",
            Self::K9 => "trebuchet_k9",
            Self::Churruca => "warship_churruca",
            Self::Yamato => "heavy_warship_yamato",
        }
    }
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
    /// The earlier signature first, then the Modern Age unit.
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

/// One military tier, using its usual training building and counters.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UniqueUnitDef {
    pub name: String,
    pub art: SignatureArt,
    pub replaces: UnitType,
    pub tier: u8,
    pub stats: UniqueUnitStats,
    pub description: String,
}

/// Signed changes to the ordinary tier. Everything else is inherited.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UniqueUnitStats {
    pub hp: i32,
    pub attack: i32,
    pub armor: i32,
    pub range: f32,
    /// Ticks between attacks. A negative change means faster fire.
    pub cooldown: i32,
    /// Food paid when ordered.
    pub food: i32,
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
