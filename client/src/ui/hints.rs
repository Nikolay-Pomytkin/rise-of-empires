//! Hints: a short note that comes up in a match the first time something
//! happens that it explains (stores full, the population cap reached, the
//! first attack), once ever for each (`Settings::hints_seen`), while
//! `Settings::show_hints` is on.
//!
//! Presentation only, from the snapshots. Unlike the tips, a hint never
//! holds the match. It uses the compact guide card in the top right until
//! put away or [`SHOWN_SECONDS`] pass. The card stays below the top bar and
//! any pins, and above the Classic and Crown HUDs; when that column is too
//! short, or a tip or the tutorial is up, the hint waits and does not spend
//! those seconds. None come up in the tutorial, which explains things its
//! own way, or while the tips are open.

mod card;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::EguiContexts;
use shared::{PlayerSnapshot, ResourceType};

use super::idle_buttons::{is_idle, Idle};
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

    /// The first paragraph of the compact card. The middle span is emphasized.
    pub fn lead(self) -> [&'static str; 3] {
        match self {
            Hint::IdleCitizens => ["Some of your citizens have ", "nothing to do", "."],
            Hint::StorageFull => ["Whatever comes in past the ", "storage cap", " is lost."],
            Hint::PopulationCap => [
                "You can't train more until the ",
                "population cap",
                " rises.",
            ],
            Hint::UnderAttack => ["The minimap rings where the ", "fighting", " is."],
            Hint::NewAge => [
                "A new age brings new ",
                "buildings, units and research",
                ".",
            ],
        }
    }

    /// The second. A key is named by what it does (`Keys::fill`).
    pub fn detail(self) -> &'static str {
        match self {
            Hint::IdleCitizens => {
                "The button under the left of the minimap selects one (double click for all): \
                 right-click a building to send them to work, or build something new."
            }
            Hint::StorageFull => {
                "A granary, lumber mill, smelter or market holds more of its resource, and a \
                 market sells what you have too much of. Or spend it."
            }
            Hint::PopulationCap => {
                "Each new age raises it, and so does the military research at the library."
            }
            Hint::UnderAttack => {
                "Select your soldiers and right-click the attackers, or press {attack_move} and \
                 click to fight everyone on the way."
            }
            Hint::NewAge => "Look over the build menu, and your barracks and library for upgrades.",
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
    /// The pending or visible hint, and seconds actually on screen.
    shown: Option<(Hint, f32)>,
    /// The tick citizens were first seen idle, of a run still going on.
    idle_since: Option<u64>,
    /// The tick last looked at.
    tick: Option<u64>,
}

pub fn reset_hints(mut hints: ResMut<Hints>) {
    *hints = Hints::default();
}

/// Reserve the first eligible hint. Only the UI knows when it becomes visible.
pub fn watch_for_hints(
    session: NonSend<SimSession>,
    news: Res<super::BattleNews>,
    tips: Res<super::Tips>,
    tutorial: Res<super::Tutorial>,
    settings: Res<Settings>,
    mut hints: ResMut<Hints>,
) {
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

    if hints.shown.is_some() || !settings.show_hints || tips.open || tutorial.running() {
        return;
    }
    if let Some(hint) = due(&facts, &settings.hints_seen) {
        hints.shown = Some((hint, 0.0));
    }
}

impl Hints {
    /// Return the hint to record on its first visible frame. A blocked card
    /// returns None from draw, leaving both its timer and the settings alone.
    fn show(
        &mut self,
        settings: &Settings,
        dt: f32,
        draw: impl FnOnce(Hint, f32) -> Option<bool>,
    ) -> Option<Hint> {
        let (hint, age) = self.shown?;
        if !settings.show_hints {
            self.shown = None;
            return None;
        }
        // Fade in over a third of a second and out over the final second.
        let opacity = ((age + dt) * 3.).min(SHOWN_SECONDS - age).clamp(0., 1.);
        let dismissed = draw(hint, opacity)?;
        self.shown = (!dismissed && age + dt < SHOWN_SECONDS).then_some((hint, age + dt));
        (!settings.hints_seen.iter().any(|key| key == hint.key())).then_some(hint)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn ui_hints(
    mut contexts: EguiContexts,
    mut hints: ResMut<Hints>,
    mut settings: ResMut<Settings>,
    images: Res<Assets<Image>>,
    buildings: Res<super::BuildIcons>,
    units: Res<super::UnitIcons>,
    pause: Res<super::PauseMenuState>,
    tips: Res<super::Tips>,
    tutorial: Res<super::Tutorial>,
    time: Res<Time>,
) {
    let seen = hints.show(&settings, time.delta_secs(), |hint, opacity| {
        if tips.open || tutorial.running() {
            return None;
        }
        let frame = pause.texture(&mut contexts, &images);
        let picture = card::picture(hint, &mut contexts, &images, &buildings, &units);
        let ctx = contexts.ctx_mut().ok()?;
        let dismissed = card::show(ctx, hint, &settings, frame, picture, opacity);
        if dismissed != Some(true) {
            ctx.request_repaint();
        }
        dismissed
    });
    // Mutably touching Settings schedules a save, so do this only once.
    if let Some(hint) = seen {
        settings.hints_seen.push(hint.key().to_owned());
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
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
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
    fn every_hint_keeps_its_advice_and_its_own_key() {
        for hint in Hint::ALL {
            assert!(hint.title().len() <= 26, "{}", hint.title());
            assert!(!hint.lead()[1].is_empty(), "{}", hint.title());
            let copy = format!("{}{}", hint.lead().concat(), hint.detail());
            assert!(copy.len() <= 320, "{hint:?}: {}", copy.len());
            let shown = crate::keys::Keys::default().fill(&copy).into_owned();
            assert!(!shown.contains('{'), "{shown}");
        }
        assert!(Hint::IdleCitizens.detail().contains("minimap"));
        assert!(Hint::IdleCitizens.detail().contains("double click"));
        assert!(Hint::StorageFull.detail().contains("granary"));
        assert!(Hint::StorageFull.lead()[1].contains("storage cap"));
        assert!(Hint::PopulationCap.detail().contains("library"));
        assert!(Hint::UnderAttack.detail().contains("press {attack_move}"));
        assert!(Hint::NewAge.detail().contains("barracks"));
        let mut keys: Vec<_> = Hint::ALL.iter().map(|hint| hint.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), Hint::ALL.len());
    }

    #[test]
    fn turning_hints_off_cancels_an_unseen_hint() {
        let mut hints = Hints {
            shown: Some((Hint::UnderAttack, 0.)),
            ..Default::default()
        };
        let mut settings = Settings {
            show_hints: false,
            ..Default::default()
        };
        let seen = hints.show(&settings, 1., |_, _| panic!("disabled hint drawn"));
        assert_eq!(seen, None);
        assert_eq!(hints.shown, None);
        settings.show_hints = true;
        assert_eq!(
            hints.show(&settings, 1., |_, _| panic!("stale hint drawn")),
            None
        );
    }

    #[test]
    fn fade_and_expiry_count_only_visible_time() {
        let hint = Hint::IdleCitizens;
        let mut hints = Hints {
            shown: Some((hint, 0.)),
            ..Default::default()
        };
        let mut settings = Settings::default();
        let first = hints.show(&settings, 0.125, |_, fade| {
            assert_eq!(fade, 0.375);
            Some(false)
        });
        assert_eq!(first, Some(hint));
        settings.hints_seen.push(first.unwrap().key().into());
        let again = hints.show(&settings, SHOWN_SECONDS - 0.625, |_, fade| {
            assert_eq!(fade, 1.);
            Some(false)
        });
        assert_eq!(again, None);
        assert_eq!(hints.show(&settings, 5., |_, _| None), None);
        assert_eq!(hints.shown, Some((hint, SHOWN_SECONDS - 0.5)));
        hints.show(&settings, 0.5, |_, fade| {
            assert_eq!(fade, 0.5);
            Some(false)
        });
        assert_eq!(hints.shown, None);
    }
}
