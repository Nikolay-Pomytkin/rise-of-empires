//! A manual report from the single-player console, sent as JSON over HTTP.

use serde::{Deserialize, Serialize};
use shared::{
    AiDifficulty, EntityId, EntityType, MapKind, Opening, PlayerId, ResourceBundle, Ruler,
    VictoryCondition,
};

pub const PATH: &str = "/feedback";
pub const MAX_BODY_BYTES: usize = 16 * 1024;
pub const MAX_MESSAGE_BYTES: usize = 2_000;
pub const MAX_SELECTION: usize = 16;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// A fresh random ID for this submission, reused when the player retries.
    pub id: String,
    pub message: String,
    pub context: GameContext,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Receipt {
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameContext {
    pub version: String,
    pub protocol_version: u16,
    pub platform: String,
    pub mode: Mode,
    pub seed: u64,
    pub map: MapKind,
    pub opening: Opening,
    pub opponents: u8,
    pub difficulty: AiDifficulty,
    pub victory: VictoryCondition,
    pub requirements: bool,
    pub goals: bool,
    pub tick: u64,
    pub tick_rate: u32,
    pub age: String,
    pub ruler: Option<Ruler>,
    pub resources: ResourceBundle,
    pub population: u32,
    pub population_cap: u32,
    pub camera: Option<CameraView>,
    pub selected: Vec<SelectedEntity>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Skirmish,
    QuickBattle,
    Tutorial,
    Loaded,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraView {
    /// Isometric camera centre, in map tiles.
    pub grid: [f32; 2],
    pub zoom: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectedEntity {
    pub id: EntityId,
    pub kind: EntityType,
    pub owner: Option<PlayerId>,
    pub grid: [f32; 2],
    pub health: Option<(u32, u32)>,
    pub construction: Option<f32>,
}

pub fn validate_message(message: &str) -> Result<(), &'static str> {
    if message.trim().is_empty() {
        return Err("Describe what you'd like to change after the feedback command.");
    }
    if message.len() > MAX_MESSAGE_BYTES {
        return Err("Keep feedback to 2,000 UTF-8 bytes or fewer.");
    }
    if message.chars().any(|c| c.is_control() && c != '\t') {
        return Err("Feedback must be one line of text.");
    }
    Ok(())
}

impl Report {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.len() != 32
            || !self
                .id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err("Invalid feedback report ID.");
        }
        validate_message(&self.message)?;
        let context = &self.context;
        let valid_label = |label: &str| {
            !label.is_empty()
                && label.len() <= 64
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
        };
        let valid_grid = |grid: [f32; 2]| grid.into_iter().all(|value| value.abs() <= 100_000.0);
        if !valid_label(&context.version)
            || !valid_label(&context.platform)
            || !valid_label(&context.age)
            || context
                .ruler
                .as_ref()
                .is_some_and(|ruler| !valid_label(&ruler.empire.0) || !valid_label(&ruler.leader.0))
            || context.opponents > shared::MAX_AI_OPPONENTS
            || context.tick_rate == 0
            || context.camera.is_some_and(|camera| {
                !valid_grid(camera.grid) || !(0.0 < camera.zoom && camera.zoom <= 100.0)
            })
            || context.selected.len() > MAX_SELECTION
            || context.selected.iter().any(|entry| {
                !valid_grid(entry.grid)
                    || entry
                        .construction
                        .is_some_and(|progress| !(0.0..=1.0).contains(&progress))
            })
        {
            return Err("Invalid match context for this feedback report.");
        }
        Ok(())
    }
}
