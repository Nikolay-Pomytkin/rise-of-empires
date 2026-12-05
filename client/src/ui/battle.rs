//! News of the war for the local player: a strip of notices at the top of
//! the screen (under attack, a city lost or taken, a rival knocked out, a
//! wonder begun, finished, or lost in the race for it), a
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
/// The strip of notices, in logical pixels.
const NEWS_WIDTH: f32 = 640.0;
/// A notice's text size.
const NEWS_TEXT: f32 = 14.0;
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

/// A wonder as the news last saw it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WonderSeen {
    kind: BuildingType,
    owner: Option<PlayerId>,
    finished: bool,
}

/// What happened to the wonders between two looks: notices for `me`, each
/// with whether it is good news, bad news, or neither. Empires are named by
/// `name`.
fn wonder_news(
    before: &BTreeMap<EntityId, WonderSeen>,
    now: &BTreeMap<EntityId, WonderSeen>,
    me: PlayerId,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    let who = |owner: Option<PlayerId>| match owner {
        Some(owner) if owner == me => "You".to_owned(),
        Some(owner) => capitalised(&name(owner)),
        None => "Someone".to_owned(),
    };
    for (id, wonder) in now {
        let what = wonder.kind.noun();
        match before.get(id) {
            None if !wonder.finished => {
                let verb = if wonder.owner == Some(me) {
                    "have"
                } else {
                    "has"
                };
                news.push((
                    format!("{} {verb} begun {what}.", who(wonder.owner)),
                    Tone::Plain,
                ));
            }
            // Finished since: whoever was building it did it, even if its
            // city fell at the same moment.
            Some(seen) if !seen.finished && wonder.finished => {
                let builder = seen.owner;
                let verb = if builder == Some(me) { "have" } else { "has" };
                let tone = if builder == Some(me) {
                    Tone::Good
                } else {
                    Tone::Plain
                };
                news.push((format!("{} {verb} finished {what}!", who(builder)), tone));
            }
            _ => {}
        }
    }
    // The player's foundations gone because someone else finished first.
    for (id, seen) in before {
        if seen.finished || seen.owner != Some(me) || now.contains_key(id) {
            continue;
        }
        let winner = now
            .values()
            .find(|w| w.kind == seen.kind && w.finished)
            .map(|w| w.owner);
        if let Some(winner) = winner {
            news.push((
                format!(
                    "{} finished {} first: your foundation is lost.",
                    who(winner),
                    seen.kind.noun()
                ),
                Tone::Bad,
            ));
        }
    }
    news
}

/// Players reaching a new age between two looks (each player's age id):
/// notices for `me`, louder for a new era. Ages and eras are named by
/// `age` (its name, and its era's name if it is the first of one) and
/// empires by `name`.
fn age_news(
    before: &BTreeMap<PlayerId, String>,
    now: &BTreeMap<PlayerId, String>,
    me: PlayerId,
    age: impl Fn(&str) -> Option<(String, Option<String>)>,
    name: impl Fn(PlayerId) -> String,
) -> Vec<(String, Tone)> {
    let mut news = Vec::new();
    for (player, id) in now {
        if before.get(player).is_none_or(|was| was == id) {
            continue;
        }
        let Some((age, era)) = age(id) else {
            continue;
        };
        let text = match (player == &me, era) {
            (true, Some(era)) => format!("You have reached the {age}, and a new era: {era}!"),
            (true, None) => format!("You have reached the {age}."),
            (false, Some(era)) => format!(
                "{} has reached the {age}, and a new era: {era}.",
                capitalised(&name(*player))
            ),
            (false, None) => format!("{} has reached the {age}.", capitalised(&name(*player))),
        };
        news.push((
            text,
            if player == &me {
                Tone::Good
            } else {
                Tone::Plain
            },
        ));
    }
    news
}

/// Good news, bad news, or neither: the notice's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tone {
    Good,
    Bad,
    Plain,
}

impl Tone {
    fn colour(self) -> egui::Color32 {
        match self {
            Tone::Good => palette::BONUS,
            Tone::Bad => palette::DANGER,
            Tone::Plain => palette::GOLD_BRIGHT,
        }
    }
}

fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// What the player has been told, and what the last snapshot looked like.
#[derive(Resource, Default)]
pub struct BattleNews {
    notices: Vec<Notice>,
    /// The tick last looked at.
    tick: Option<u64>,
    /// Owner of every finished town center, as last seen.
    cities: BTreeMap<EntityId, Option<PlayerId>>,
    /// Every wonder, finished or going up, as last seen.
    wonders: BTreeMap<EntityId, WonderSeen>,
    statuses: BTreeMap<PlayerId, PlayerStatus>,
    /// Every player's age, as last seen.
    ages: BTreeMap<PlayerId, String>,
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
    roster: Res<crate::session::MatchRoster>,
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

    // Wonders begun, finished, and lost in the race for them.
    let wonders: BTreeMap<EntityId, WonderSeen> = snapshot
        .entities
        .iter()
        .filter_map(|e| {
            let EntityType::Building(kind) = e.entity_type else {
                return None;
            };
            let def = session.info.as_ref()?.building_def(kind)?;
            def.is_wonder().then_some((
                e.id,
                WonderSeen {
                    kind,
                    owner: e.owner,
                    finished: e.construction.is_none(),
                },
            ))
        })
        .collect();
    if !first {
        for (text, tone) in wonder_news(&news.wonders, &wonders, me, |p| roster.empire_name(p)) {
            news.tell(text, tone.colour());
        }
    }
    news.wonders = wonders;

    // Players going up the ages.
    let ages: BTreeMap<PlayerId, String> = snapshot
        .players
        .iter()
        .map(|p| (p.id, p.current_age.0.clone()))
        .collect();
    if !first {
        if let Some(info) = session.info.as_ref() {
            let tree = info.tech_tree();
            let named = |id: &str| {
                let age = tree.get_age(id)?;
                let new_era = tree
                    .age_before(age)
                    .is_some_and(|before| before.era != age.era);
                let era = new_era
                    .then(|| tree.era(age.era).map(|era| era.name.clone()))
                    .flatten();
                Some((age.name.clone(), era))
            };
            for (text, tone) in age_news(&news.ages, &ages, me, named, |p| roster.empire_name(p)) {
                news.tell(text, tone.colour());
            }
        }
    }
    news.ages = ages;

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

/// The notices, in a strip under the leader's medallion.
pub fn ui_battle_news(mut contexts: EguiContexts, news: Res<BattleNews>) {
    if news.notices.is_empty() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    egui::Area::new(egui::Id::new("battle_news"))
        .anchor(
            egui::Align2::CENTER_TOP,
            egui::vec2(0.0, super::leader_medallion::BOTTOM + 10.0),
        )
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            // Wide enough for a new era's notice on one line.
            ui.set_width(NEWS_WIDTH);
            ui.vertical_centered(|ui| {
                for notice in &news.notices {
                    // Fades over its last second.
                    let fade = notice.left.clamp(0.0, 1.0);
                    let colour = notice.colour.gamma_multiply(fade);
                    // As wide as its line, centred in the strip.
                    let line = ui
                        .painter()
                        .layout_no_wrap(
                            notice.text.clone(),
                            egui::FontId::proportional(NEWS_TEXT),
                            colour,
                        )
                        .size()
                        .x;
                    let frame = theme::hud_frame().multiply_with_opacity(fade);
                    let width = (line + frame.total_margin().sum().x + 4.0).min(NEWS_WIDTH);
                    ui.allocate_ui(egui::vec2(width, 0.0), |ui| {
                        frame.show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&notice.text)
                                    .size(NEWS_TEXT)
                                    .color(colour),
                            );
                        });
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

#[cfg(test)]
mod tests {
    use super::*;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    #[test]
    fn everyone_hears_of_a_new_age_and_louder_of_a_new_era() {
        let ages = |mine: &str, theirs: &str| {
            BTreeMap::from([(ME, mine.to_owned()), (RIVAL, theirs.to_owned())])
        };
        let named = |id: &str| match id {
            "classical" => Some(("Classical Age".to_owned(), None)),
            "medieval" => Some(("Medieval Age".to_owned(), Some("Middle Ages".to_owned()))),
            _ => None,
        };
        let name = |_| "the Franks".to_owned();
        let news = age_news(
            &ages("ancient", "classical"),
            &ages("classical", "medieval"),
            ME,
            named,
            name,
        );
        assert_eq!(
            news,
            [
                ("You have reached the Classical Age.".to_owned(), Tone::Good),
                (
                    "The Franks has reached the Medieval Age, and a new era: Middle Ages."
                        .to_owned(),
                    Tone::Plain
                ),
            ]
        );
        // Nothing changed, or a player not seen before: nothing to tell.
        let same = ages("classical", "medieval");
        assert!(age_news(&same, &same, ME, named, name).is_empty());
        assert!(age_news(&BTreeMap::new(), &same, ME, named, name).is_empty());
    }

    fn seen(kind: BuildingType, owner: PlayerId, finished: bool) -> WonderSeen {
        WonderSeen {
            kind,
            owner: Some(owner),
            finished,
        }
    }

    fn name(player: PlayerId) -> String {
        format!("the Empire of {}", player.0)
    }

    #[test]
    fn a_wonder_begun_and_finished_is_news_to_everyone() {
        let library = BuildingType::GreatLibrary;
        let before = BTreeMap::new();
        let begun = BTreeMap::from([(EntityId(7), seen(library, RIVAL, false))]);
        assert_eq!(
            wonder_news(&before, &begun, ME, name),
            vec![(
                "The Empire of 2 has begun the Great Library.".to_owned(),
                Tone::Plain
            )]
        );
        let finished = BTreeMap::from([(EntityId(7), seen(library, RIVAL, true))]);
        assert_eq!(
            wonder_news(&begun, &finished, ME, name),
            vec![(
                "The Empire of 2 has finished the Great Library!".to_owned(),
                Tone::Plain
            )]
        );
        // Nothing more while it stands.
        assert!(wonder_news(&finished, &finished, ME, name).is_empty());
    }

    #[test]
    fn losing_the_race_costs_the_foundation() {
        let gardens = BuildingType::HangingGardens;
        let before = BTreeMap::from([
            (EntityId(3), seen(gardens, ME, false)),
            (EntityId(4), seen(gardens, RIVAL, false)),
        ]);
        let after = BTreeMap::from([(EntityId(4), seen(gardens, RIVAL, true))]);
        let news = wonder_news(&before, &after, ME, name);
        assert_eq!(
            news,
            vec![
                (
                    "The Empire of 2 has finished the Hanging Gardens!".to_owned(),
                    Tone::Plain
                ),
                (
                    "The Empire of 2 finished the Hanging Gardens first: your foundation is lost."
                        .to_owned(),
                    Tone::Bad
                ),
            ]
        );
        // The winner's own news.
        let mine = BTreeMap::from([(EntityId(3), seen(gardens, ME, true))]);
        let before = BTreeMap::from([(EntityId(3), seen(gardens, ME, false))]);
        assert_eq!(
            wonder_news(&before, &mine, ME, name),
            vec![(
                "You have finished the Hanging Gardens!".to_owned(),
                Tone::Good
            )]
        );
    }
}
