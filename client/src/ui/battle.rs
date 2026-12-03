//! News of the war for the local player: a strip of notices at the top of
//! the screen (under attack, a city lost or taken, a rival knocked out), a
//! countdown over every city still settling in after capture, and the end
//! of the match.
//!
//! Everything here is read from snapshots; nothing is sent to the sim.

use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::{BuildingType, EntityId, EntityType, PlayerId, PlayerStatus, VictoryCondition};

use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::presentation::VisualMap;
use crate::session::SimSession;
use crate::settings::Settings;

/// How long a notice stays up, in seconds.
const NOTICE_SECONDS: f32 = 8.0;
/// The least time between two "under attack" notices, in seconds.
const ALARM_EVERY: f32 = 20.0;
/// Notices shown at once; older ones make way.
const MOST_NOTICES: usize = 4;
const BUTTON_SIZE: egui::Vec2 = egui::vec2(240.0, 42.0);

/// One notice, with the seconds it has left.
struct Notice {
    text: String,
    colour: egui::Color32,
    left: f32,
}

/// What the player has been told, and what the last snapshot looked like.
#[derive(Resource, Default)]
pub struct BattleNews {
    notices: Vec<Notice>,
    /// The tick last looked at.
    tick: Option<u64>,
    /// Owner of every finished town center, as last seen.
    cities: BTreeMap<EntityId, Option<PlayerId>>,
    statuses: BTreeMap<PlayerId, PlayerStatus>,
    /// Seconds until another "under attack" notice may show.
    alarm_in: f32,
    /// The end of the match, once the local player has won or lost.
    ending: Option<PlayerStatus>,
    /// Whether the player has closed the end-of-match screen to watch on.
    dismissed: bool,
    /// The match this is the news of.
    seed: Option<u64>,
}

impl BattleNews {
    /// Whether the end-of-match screen is up.
    pub fn ending_shown(&self) -> bool {
        self.ending.is_some() && !self.dismissed
    }

    fn tell(&mut self, text: impl Into<String>, colour: egui::Color32) {
        self.notices.push(Notice {
            text: text.into(),
            colour,
            left: NOTICE_SECONDS,
        });
        let extra = self.notices.len().saturating_sub(MOST_NOTICES);
        self.notices.drain(..extra);
    }
}

/// Forget the last match's news.
pub fn reset_battle_news(mut news: ResMut<BattleNews>) {
    *news = BattleNews::default();
}

/// Compare the newest snapshot with the last and post notices.
pub fn watch_the_war(
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut news: ResMut<BattleNews>,
) {
    // Notices wait while the game is paused.
    let dt = if *state.get() == GameState::Paused {
        0.0
    } else {
        time.delta_secs()
    };
    news.alarm_in = (news.alarm_in - dt).max(0.0);
    for notice in &mut news.notices {
        notice.left -= dt;
    }
    news.notices.retain(|notice| notice.left > 0.0);

    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    if news.tick == Some(snapshot.tick) {
        return;
    }
    // A new match (or a loaded one) starts the news over.
    if news.seed != Some(session.seed) || news.tick.is_some_and(|tick| tick > snapshot.tick) {
        *news = BattleNews {
            seed: Some(session.seed),
            ..BattleNews::default()
        };
    }
    let first = news.tick.is_none();
    news.tick = Some(snapshot.tick);
    let me = selection.active_player;
    let victory = session
        .info
        .as_ref()
        .map_or(VictoryCondition::default(), |info| info.victory());
    let capital = snapshot
        .players
        .iter()
        .find(|p| p.id == me)
        .and_then(|p| p.capital);

    // Cities changing hands.
    let cities: BTreeMap<EntityId, Option<PlayerId>> = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.entity_type == EntityType::Building(BuildingType::TownCenter)
                && e.construction.is_none()
        })
        .map(|e| (e.id, e.owner))
        .collect();
    if !first {
        for (id, owner) in &cities {
            let Some(before) = news.cities.get(id).copied() else {
                continue;
            };
            if before == *owner {
                continue;
            }
            if before == Some(me) {
                let text = if capital == Some(*id) && victory == VictoryCondition::Capital {
                    "Your capital has fallen! Take it back within a minute or lose the match."
                } else {
                    "A city of yours has fallen! It can be taken back for a minute."
                };
                news.tell(text, palette::DANGER);
            } else if *owner == Some(me) {
                news.tell(
                    "You have taken a city. It settles in for a minute.",
                    palette::BONUS,
                );
            }
        }
    }
    news.cities = cities;

    // Players knocked out, and the end of the match.
    for player in &snapshot.players {
        let before = news.statuses.insert(player.id, player.status);
        if first || before == Some(player.status) {
            continue;
        }
        match player.status {
            PlayerStatus::Defeated if player.id != me => {
                news.tell(
                    format!("Player {} has been defeated.", player.id.0),
                    palette::GOLD_BRIGHT,
                );
            }
            PlayerStatus::Defeated | PlayerStatus::Won if player.id == me => {
                news.ending = Some(player.status);
            }
            _ => {}
        }
    }
    // A match loaded or joined after it ended.
    if first {
        news.ending = snapshot
            .players
            .iter()
            .find(|p| p.id == me)
            .map(|p| p.status)
            .filter(|status| *status != PlayerStatus::Playing);
    }

    // Under attack: a rival is fighting something of the player's.
    if news.alarm_in <= 0.0 {
        let mine: BTreeSet<EntityId> = snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(me))
            .map(|e| e.id)
            .collect();
        let attacked = snapshot.entities.iter().any(|e| {
            e.owner != Some(me)
                && e.combat
                    .is_some_and(|c| c.in_range && mine.contains(&c.target))
        });
        if attacked {
            news.tell("You are under attack!", palette::DANGER);
            news.alarm_in = ALARM_EVERY;
        }
    }
}

/// The notices, in a strip under the top of the screen.
pub fn ui_battle_news(mut contexts: EguiContexts, news: Res<BattleNews>) {
    if news.notices.is_empty() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    egui::Area::new(egui::Id::new("battle_news"))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 100.0))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                for notice in &news.notices {
                    // Fades over its last second.
                    let fade = notice.left.clamp(0.0, 1.0);
                    theme::hud_frame()
                        .multiply_with_opacity(fade)
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&notice.text)
                                    .size(14.0)
                                    .color(notice.colour.gamma_multiply(fade)),
                            );
                        });
                    ui.add_space(4.0);
                }
            });
        });
}

/// "Assimilating · 42 s" over every city the player can see that is still
/// settling in after capture.
pub fn ui_assimilating_labels(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    settings: Res<Settings>,
    visuals: Res<VisualMap>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let me = selection.active_player;
    let rate = session.tick_rate.max(1);
    for entity in &snapshot.entities {
        // Every building in a captured city assimilates; the city's town
        // center speaks for them.
        let Some(left) = entity.assimilating else {
            continue;
        };
        if entity.entity_type != EntityType::Building(BuildingType::TownCenter) {
            continue;
        }
        let (x, z) = (entity.position[0], entity.position[2]);
        if !fog
            .as_deref()
            .is_none_or(|fog| fog.shows(me, entity.owner, x, z))
        {
            continue;
        }
        let Some(bar) = visuals.bar_height(entity.id) else {
            continue;
        };
        let ground = grid_to_screen(x, z);
        let world = Vec3::new(ground.x, ground.y + bar + 10.0, 0.0);
        let Ok(viewport) = camera.world_to_viewport(camera_transform, world) else {
            continue;
        };
        let at = viewport / settings.ui_scale.max(0.1);
        egui::Area::new(egui::Id::new(("assimilating", entity.id.0)))
            .order(egui::Order::Background)
            .interactable(false)
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(egui::pos2(at.x, at.y))
            .show(ctx, |ui| {
                theme::hud_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("Assimilating · {} s", left.div_ceil(rate)))
                            .size(12.5)
                            .color(theme::team_color(entity.owner)),
                    );
                });
            });
    }
}

/// Victory or defeat, once: keep watching, or back to the main menu.
pub fn ui_match_end(
    mut contexts: EguiContexts,
    mut news: ResMut<BattleNews>,
    mut next_state: ResMut<NextState<GameState>>,
    session: NonSend<SimSession>,
) {
    let Some(ending) = news.ending else {
        return;
    };
    if news.dismissed {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let won = ending == PlayerStatus::Won;
    let (title, line) = if won {
        ("Victory", "Every rival has fallen before you.")
    } else {
        ("Defeat", "Your empire has fallen.")
    };
    let stay = if won || !session.remote {
        "Keep Playing"
    } else {
        "Keep Watching"
    };
    theme::paint_modal_scrim(ctx);
    // Nothing behind the screen takes a click.
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("match_end_shield"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.allocate_rect(screen, egui::Sense::click());
        });
    egui::Area::new(egui::Id::new("match_end"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            theme::plaque_frame().show(ui, |ui| {
                ui.set_width(320.0);
                ui.spacing_mut().item_spacing.y = 10.0;
                ui.vertical_centered(|ui| {
                    theme::paint_heading(ui, title, line);
                    ui.add_space(14.0);
                    if theme::atlas_button(ui, stay, BUTTON_SIZE, true).clicked() {
                        news.dismissed = true;
                    }
                    let leave = if session.remote {
                        "Leave Match"
                    } else {
                        "Main Menu"
                    };
                    if theme::atlas_button(ui, leave, BUTTON_SIZE, true).clicked() {
                        news.dismissed = true;
                        next_state.set(GameState::MainMenu);
                    }
                });
            });
        });
}
