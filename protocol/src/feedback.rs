//! Manual feedback sent as JSON over HTTP, independent of usage reports.

use serde::{Deserialize, Serialize};
use shared::{
    AiDifficulty, EntityId, EntityType, MapKind, Opening, PlayerId, ResourceBundle, Ruler,
    VictoryCondition,
};

pub const PATH: &str = "/feedback";
/// Retain the old report budget, including the JSON envelope.
pub const MAX_METADATA_BYTES: usize = 16 * 1024;
pub const MAX_SCREENSHOT_WIDTH: u32 = 960;
pub const MAX_SCREENSHOT_HEIGHT: u32 = 540;
pub const MAX_SCREENSHOT_BYTES: usize = 512 * 1024;
pub const MAX_SCREENSHOT_BASE64_BYTES: usize = MAX_SCREENSHOT_BYTES.div_ceil(3) * 4;
pub const MAX_BODY_BYTES: usize = MAX_METADATA_BYTES + MAX_SCREENSHOT_BASE64_BYTES;
pub const MAX_MESSAGE_BYTES: usize = 2_000;
pub const MAX_SELECTION: usize = 16;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    /// A fresh random ID for this submission, reused when the player retries.
    pub id: String,
    pub message: String,
    pub context: Context,
    /// One explicitly attached game view, standard base64 of an RGB8 PNG.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshot: Option<String>,
}

/// Match reports without attachments keep the original console wire format.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Context {
    Match(GameContext),
    Menu(MenuContext),
}

/// Outside a local match, never include stale game data or network details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuContext {
    pub version: String,
    pub protocol_version: u16,
    pub platform: String,
    pub mode: MenuMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuMode {
    MainMenu,
    Multiplayer,
    Spectator,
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
        return Err("Describe what you'd like to change.");
    }
    if message.len() > MAX_MESSAGE_BYTES {
        return Err("Keep feedback to 2,000 UTF-8 bytes or fewer.");
    }
    if message.chars().any(|c| c.is_control() && c != '\t') {
        return Err("Feedback must be one line of text.");
    }
    Ok(())
}

pub fn valid_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 64
        && label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-+".contains(&b))
}

impl Report {
    pub fn validate(&self) -> Result<(), &'static str> {
        if !valid_id(&self.id) {
            return Err("Invalid feedback report ID.");
        }
        validate_message(&self.message)?;
        if let Some(image) = &self.screenshot {
            if image.is_empty() || image.len() > MAX_SCREENSHOT_BASE64_BYTES {
                return Err("A feedback screenshot must be a PNG of at most 512 KiB.");
            }
        }
        let context = match &self.context {
            Context::Match(context) => context,
            Context::Menu(menu) => {
                if !valid_label(&menu.version) || !valid_label(&menu.platform) {
                    return Err("Invalid feedback version or platform.");
                }
                if self.screenshot.is_some() && menu.mode != MenuMode::MainMenu {
                    return Err("Screenshots are unavailable in multiplayer or spectator mode.");
                }
                return Ok(());
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_details_are_minimal_and_only_local_views_allow_an_attachment() {
        let mut report = Report {
            id: "a".repeat(32),
            message: "More contrast, please".to_owned(),
            context: Context::Menu(MenuContext {
                version: "0.17.0".to_owned(),
                protocol_version: crate::PROTOCOL_VERSION,
                platform: "web".to_owned(),
                mode: MenuMode::MainMenu,
            }),
            screenshot: None,
        };
        assert!(report.validate().is_ok());
        let mut json = serde_json::to_value(&report).unwrap();
        assert!(json.get("screenshot").is_none());
        assert_eq!(json["context"]["mode"], "main_menu");
        assert_eq!(
            serde_json::from_value::<Report>(json.clone()).unwrap(),
            report
        );
        json["context"]["chat"] = serde_json::json!("hello");
        assert!(serde_json::from_value::<Report>(json).is_err());

        report.screenshot = Some("x".repeat(MAX_SCREENSHOT_BASE64_BYTES + 1));
        assert!(report.validate().is_err());
        for mode in [MenuMode::Multiplayer, MenuMode::Spectator] {
            let Context::Menu(menu) = &mut report.context else {
                unreachable!()
            };
            menu.mode = mode;
            report.screenshot = Some("YWJj".to_owned());
            assert!(report.validate().is_err());
            report.screenshot = None;
            assert!(report.validate().is_ok());
        }
    }
}
