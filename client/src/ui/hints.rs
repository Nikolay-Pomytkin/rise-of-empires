//! Hints: a short note that comes up in a match the first time something
//! happens that it explains (stores full, the population cap reached, the
//! first attack), once ever for each (`Settings::hints_seen`), while
//! `Settings::show_hints` is on.
//!
//! Presentation only, from the snapshots. Unlike the tips, a hint never
//! holds the match: it sits in the top right corner until put away or
//! [`SHOWN_SECONDS`] pass. None come up in the tutorial, which explains
//! things its own way, or while the tips are open.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use shared::{PlayerSnapshot, ResourceType};

use super::idle_buttons::{is_idle, Idle};
use super::theme::{self, palette};
use crate::session::SimSession;
use crate::settings::Settings;

/// Something a hint explains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    IdleCitizens,
    StorageFull,
    PopulationCap,
    UnderAttack,
    NewAge,
}

impl Hint {
    /// In the order they are looked for: the most pressing first.
    pub const ALL: [Hint; 5] = [
        Hint::UnderAttack,
        Hint::IdleCitizens,
        Hint::PopulationCap,
        Hint::StorageFull,
        Hint::NewAge,
    ];

    /// How it is remembered as seen, in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            Hint::IdleCitizens => "idle_citizens",
            Hint::StorageFull => "storage_full",
            Hint::PopulationCap => "population_cap",
            Hint::UnderAttack => "under_attack",
            Hint::NewAge => "new_age",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Hint::IdleCitizens => "Idle citizens",
            Hint::StorageFull => "Your stores are full",
            Hint::PopulationCap => "Population cap reached",
            Hint::UnderAttack => "You are under attack",
            Hint::NewAge => "A new age",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Hint::IdleCitizens => {
                "Some of your citizens have nothing to do. The button under the left of the \
                 minimap selects one (double click for all): right click a building to send \
                 them to work, or build something new."
            }
            Hint::StorageFull => {
                "Whatever comes in past the cap is lost. A granary, lumber mill, smelter or \
                 market holds more of its resource, and a market sells what you have too \
                 much of. Or spend it."
            }
            Hint::PopulationCap => {
                "You can't train more until the cap rises. Each new age raises it, and so \
                 does the military research at the library."
            }
            Hint::UnderAttack => {
                "The minimap rings where the fighting is. Select your soldiers and right \
                 click the attackers, or press A and click to fight everyone on the way."
            }
            Hint::NewAge => {
                "A new age brings new buildings, units and research. Look over the build \
                 menu, and your barracks and library for upgrades."
            }
        }
    }
}

/// What the hints are looked for in: the local player's side of the
/// match, now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HintFacts {
    /// How long, in seconds, some of the player's citizens have stood idle.
    pub idle_seconds: f32,
    /// Some resource is at its cap.
    pub storage_full: bool,
    /// The population is at its cap.
    pub at_population_cap: bool,
    /// Someone is attacking the player (`BattleNews::alarm`).
    pub under_attack: bool,
    /// The player has left the first age.
    pub past_first_age: bool,
}

/// How long citizens stand idle before the hint about them: a citizen
/// finds work by itself after a while, so a short wait means nothing.
pub const IDLE_HINT_SECONDS: f32 = 8.0;
/// How long a hint stays up unless put away.
pub const SHOWN_SECONDS: f32 = 25.0;

/// The hint `facts` call for that hasn't been shown before, if any.
pub fn due(facts: &HintFacts, seen: &[String]) -> Option<Hint> {
    Hint::ALL.into_iter().find(|hint| {
        !seen.iter().any(|key| key == hint.key())
            && match hint {
                Hint::IdleCitizens => facts.idle_seconds >= IDLE_HINT_SECONDS,
                Hint::StorageFull => facts.storage_full,
                Hint::PopulationCap => facts.at_population_cap,
                Hint::UnderAttack => facts.under_attack,
                Hint::NewAge => facts.past_first_age,
            }
    })
}

/// Whether one of `player`'s resources is at its cap. Oil counts only once
/// it can be stored.
pub fn storage_full(player: &PlayerSnapshot) -> bool {
    ResourceType::ALL.into_iter().any(|resource| {
        let cap = player.storage.get(resource);
        cap > 0 && player.resources.get(resource) >= cap
    })
}

/// The hint up now, and what has been seen of this match.
#[derive(Resource, Default)]
pub struct Hints {
    /// The hint up, and how long it has been.
    shown: Option<(Hint, f32)>,
    /// The tick citizens were first seen idle, of a run still going on.
    idle_since: Option<u64>,
    /// The tick last looked at.
    tick: Option<u64>,
}

pub fn reset_hints(mut hints: ResMut<Hints>) {
    *hints = Hints::default();
}

/// Look at each new snapshot for something a hint explains, and bring it
/// up (marking it seen) when nothing else is.
pub fn watch_for_hints(
    time: Res<Time>,
    session: NonSend<SimSession>,
    news: Res<super::BattleNews>,
    tips: Res<super::Tips>,
    tutorial: Res<super::Tutorial>,
    mut settings: ResMut<Settings>,
    mut hints: ResMut<Hints>,
) {
    if let Some((_, age)) = hints.shown.as_mut() {
        *age += time.delta_secs();
        if *age > SHOWN_SECONDS {
            hints.shown = None;
        }
    }
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    // A replay is watched, not played: nothing in it is the player's to do.
    if !session.started || session.watching() || hints.tick == Some(snapshot.tick) {
        return;
    }
    hints.tick = Some(snapshot.tick);
    let me = session.player;
    let Some(player) = snapshot.players.iter().find(|p| p.id == me) else {
        return;
    };

    let before = |id: shared::EntityId| {
        let previous = session.previous.as_ref()?;
        let i = previous
            .entities
            .binary_search_by_key(&id.0, |e| e.id.0)
            .ok()?;
        Some(previous.entities[i].position)
    };
    let idle = snapshot
        .entities
        .iter()
        .any(|entity| is_idle(Idle::Citizens, entity, before(entity.id), me));
    hints.idle_since = match (idle, hints.idle_since) {
        (false, _) => None,
        (true, Some(since)) => Some(since),
        (true, None) => Some(snapshot.tick),
    };
    let rate = session.tick_rate.max(1) as f32;
    let first_age = session
        .info
        .as_ref()
        .map(|info| info.tech_tree().first_age().id.clone());
    let facts = HintFacts {
        idle_seconds: hints
            .idle_since
            .map_or(0.0, |since| (snapshot.tick - since) as f32 / rate),
        storage_full: storage_full(player),
        at_population_cap: player.population_cap > 0 && player.population >= player.population_cap,
        under_attack: news.alarm().is_some(),
        past_first_age: first_age.is_some_and(|first| player.current_age.0 != first),
    };

    if hints.shown.is_some() || !settings.show_hints || tips.holds() || tutorial.running() {
        return;
    }
    if let Some(hint) = due(&facts, &settings.hints_seen) {
        settings.hints_seen.push(hint.key().to_owned());
        hints.shown = Some((hint, 0.0));
    }
}

const WIDTH: f32 = 290.0;

pub fn ui_hints(mut contexts: EguiContexts, mut hints: ResMut<Hints>) {
    let Some((hint, age)) = hints.shown else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    // Fades in, and out over the last second.
    let fade = (age * 3.0)
        .min(1.0)
        .min(SHOWN_SECONDS - age)
        .clamp(0.0, 1.0);
    let mut close = false;
    // Under the goals panel or the pins, if they are up.
    let top = super::limits::below_column(ctx, 58.0);
    egui::Area::new(egui::Id::new("hint"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-12.0, top))
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            ui.set_opacity(fade);
            theme::plaque_frame()
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
                    ui.label(
                        egui::RichText::new("Hint")
                            .size(11.0)
                            .color(palette::PARCHMENT_DIM),
                    );
                    let title = theme::display_galley(ui, hint.title(), 16.0, 0.8, palette::GOLD);
                    let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, title, palette::GOLD);
                    let text = theme::wrapped_galley(
                        ui,
                        hint.text(),
                        egui::FontId::proportional(12.5),
                        palette::PARCHMENT,
                        WIDTH,
                        usize::MAX,
                    );
                    let (rect, _) = ui.allocate_exact_size(text.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, text, palette::PARCHMENT);
                    close =
                        theme::atlas_button(ui, "Got it", egui::vec2(96.0, 26.0), true).clicked();
                });
        });
    if close {
        hints.shown = None;
    } else {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hint_comes_once_and_the_most_pressing_first() {
        let facts = HintFacts {
            idle_seconds: IDLE_HINT_SECONDS,
            storage_full: true,
            under_attack: true,
            ..HintFacts::default()
        };
        let mut seen = Vec::new();
        let mut order = Vec::new();
        while let Some(hint) = due(&facts, &seen) {
            seen.push(hint.key().to_owned());
            order.push(hint);
        }
        assert_eq!(
            order,
            [Hint::UnderAttack, Hint::IdleCitizens, Hint::StorageFull]
        );
        assert_eq!(due(&HintFacts::default(), &[]), None);
    }

    #[test]
    fn a_short_rest_is_not_idleness() {
        let resting = HintFacts {
            idle_seconds: IDLE_HINT_SECONDS - 1.0,
            ..HintFacts::default()
        };
        assert_eq!(due(&resting, &[]), None);
    }

    #[test]
    fn stores_are_full_only_at_a_cap_there_is() {
        let mut player = PlayerSnapshot {
            id: shared::PlayerId::PLAYER_1,
            resources: shared::ResourceBundle::ZERO,
            population: 0,
            population_cap: 30,
            current_age: shared::AgeId::new("ancient_age"),
            researched_techs: Vec::new(),
            storage: shared::ResourceBundle::ZERO,
            income: shared::ResourceBundle::ZERO,
            ordered: Vec::new(),
            status: Default::default(),
            capital: None,
            land_share: 0,
            trade_roads: Vec::new(),
            ruler: None,
            rares: Vec::new(),
            looted: shared::ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        };
        // Nothing stored where nothing can be.
        assert!(!storage_full(&player));
        player.storage.wood = 500;
        player.resources.wood = 499;
        assert!(!storage_full(&player));
        player.resources.wood = 500;
        assert!(storage_full(&player));
    }

    #[test]
    fn every_hint_fits_its_panel_and_has_its_own_key() {
        for hint in Hint::ALL {
            assert!(hint.title().len() <= 26, "{}", hint.title());
            assert!(
                hint.text().len() <= 240,
                "{:?}: {}",
                hint,
                hint.text().len()
            );
        }
        let mut keys: Vec<_> = Hint::ALL.iter().map(|hint| hint.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Hint::ALL.len());
    }
}
