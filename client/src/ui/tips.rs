//! A painted card holds a local match. A server match keeps running, with
//! just the compact card in the upper right taking pointer input.

mod catalog;
mod panel;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiTextureHandle};

use super::{main_menu::Scene, BuildIcons, PauseMenuState, UnitIcons};
use crate::session::SimSession;
use crate::settings::Settings;
use catalog::{Icon, TIPS};

/// State shared by the match-start cards and the tutorial pause.
#[derive(Resource, Default)]
pub struct Tips {
    /// Whether it is up.
    pub open: bool,
    /// The tip shown, an index into [`TIPS`].
    at: usize,
    compact: bool,
    // Keep only the current tip's painting alive. Egui holds a weak reference.
    painting: Option<(Scene, Handle<Image>)>,
    /// Whether this match has had its chance to show them.
    offered: bool,
    /// One of the tutorial's plaques is up (`ui::tutorial`), which holds a
    /// match the same way.
    pub tutorial_holds: bool,
}

impl Tips {
    /// Whether a match the client runs waits for the plaque to close, or
    /// for one of the tutorial's.
    pub fn holds(&self) -> bool {
        self.modal() || self.tutorial_holds
    }

    pub(crate) fn modal(&self) -> bool {
        self.open && !self.compact
    }

    /// Show the tips, from the one after the last seen, if the player
    /// wants them.
    fn offer(&mut self, settings: &Settings, remote: bool) {
        self.offered = true;
        if settings.show_tips {
            self.open = true;
            self.compact = remote;
            self.at = settings.next_tip % TIPS.len();
        }
    }

    fn step(&mut self, forward: bool) {
        let count = TIPS.len();
        self.at = if forward {
            (self.at + 1) % count
        } else {
            (self.at + count - 1) % count
        };
    }

    /// Put it away; the next match opens on the tip after this one.
    pub(crate) fn close(&mut self, settings: &mut Settings) {
        self.open = false;
        self.painting = None;
        let next = (self.at + 1) % TIPS.len();
        if settings.next_tip != next {
            settings.next_tip = next;
        }
    }
}

/// Bring the tips up once a match has begun, once per match; never in the
/// tutorial, which explains things its own way.
pub fn offer_tips(
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    setup: Res<crate::game_state::GameSetupData>,
    mut tips: ResMut<Tips>,
) {
    if session.started && !tips.offered {
        // Nor in a saved match carried on, which the player knows already.
        // Nor over a replay, which is watched rather than played.
        if (setup.tutorial || session.loaded || session.watching()) && !session.remote {
            tips.offered = true;
        } else {
            tips.offer(&settings, session.remote);
        }
    }
}

/// Leaving a match: the next one offers them again.
pub fn reset_tips(mut tips: ResMut<Tips>) {
    *tips = Tips::default();
}

/// Dev capture: no tips plaque over the map.
#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub fn suppress_for_capture(mut tips: ResMut<Tips>) {
    *tips = Tips {
        offered: true,
        ..default()
    };
}

#[allow(clippy::too_many_arguments)]
pub fn ui_tips(
    mut contexts: EguiContexts,
    mut settings: ResMut<Settings>,
    mut tips: ResMut<Tips>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    buildings: Res<BuildIcons>,
    units: Res<UnitIcons>,
    pause: Res<PauseMenuState>,
) {
    if !tips.open {
        return;
    }
    let tip = &TIPS[tips.at];
    let frame = pause.texture(&mut contexts, &images);
    let handle = if tips.compact {
        match tip.icon {
            Icon::Building(kind) => buildings.0.get(&kind),
            Icon::Unit(kind, tier) => units.0.get(&(kind, tier)),
        }
        .map(|art| &**art)
    } else {
        if tips
            .painting
            .as_ref()
            .is_none_or(|(scene, _)| *scene != tip.scene)
        {
            tips.painting = Some((tip.scene, server.load(tip.scene.path(1080))));
        }
        tips.painting.as_ref().map(|(_, h)| h)
    };
    let picture = handle
        .filter(|h| images.contains(h.id()))
        .map(|h| contexts.add_image(EguiTextureHandle::Weak(h.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let panel = panel::Panel {
        frame,
        picture,
        compact: tips.compact,
    };
    match panel.show(ctx, tips.at, &settings) {
        Some(panel::Action::Step(forward)) => tips.step(forward),
        Some(panel::Action::Toggle) => settings.show_tips = !settings.show_tips,
        Some(panel::Action::Close) => tips.close(&mut settings),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_match_opens_on_the_tip_after_the_last_one_seen() {
        let mut settings = Settings::default();
        let mut tips = Tips::default();
        tips.offer(&settings, false);
        assert!(tips.open);
        assert_eq!(tips.at, 0);
        tips.step(true);
        tips.step(true);
        tips.close(&mut settings);
        assert!(!tips.open);
        assert_eq!(settings.next_tip, 3);

        // The next match.
        let mut tips = Tips::default();
        tips.offer(&settings, false);
        assert_eq!(tips.at, 3);
        // Back past the first goes round to the last, and on past the last
        // to the first.
        let mut tips = Tips::default();
        tips.offer(&Settings::default(), false);
        tips.step(false);
        assert_eq!(tips.at, TIPS.len() - 1);
        tips.close(&mut settings);
        assert_eq!(settings.next_tip, 0);
    }

    #[test]
    fn only_painted_tips_hold_a_match_and_the_camera() {
        for remote in [false, true] {
            let mut tips = Tips::default();
            let mut settings = Settings {
                next_tip: 21,
                ..default()
            };
            tips.offer(&settings, remote);
            assert_eq!(tips.modal(), !remote);
            assert_eq!(tips.holds(), !remote);
            assert_eq!(TIPS[tips.at].title, "Crossing water");
            tips.step(true);
            tips.close(&mut settings);
            assert!(!tips.holds());
            assert_eq!(settings.next_tip, 23);
        }
    }

    #[test]
    fn escape_goes_to_chat_then_tip_then_pause() {
        use crate::game_state::{handle_pause_input, GameState};
        use crate::ui::{BattleNews, ChatBox, DevConsole};

        let mut tips = Tips::default();
        tips.offer(&Settings::default(), true);
        let mut keys = ButtonInput::default();
        keys.press(KeyCode::Escape);
        let mut app = App::new();
        app.insert_resource(keys)
            .insert_resource(tips)
            .init_resource::<Settings>()
            .init_resource::<crate::input::BuildingPlacementState>()
            .init_resource::<crate::input::InputState>()
            .init_resource::<DevConsole>()
            .init_resource::<ChatBox>()
            .init_resource::<BattleNews>()
            .init_resource::<NextState<GameState>>()
            .insert_non_send(SimSession::default())
            .add_systems(Update, handle_pause_input);
        app.world_mut().resource_mut::<ChatBox>().open = true;
        app.update();
        assert!(app.world().resource::<Tips>().open);
        app.world_mut().resource_mut::<ChatBox>().open = false;
        app.update();
        assert!(!app.world().resource::<Tips>().open);
        assert_eq!(app.world().resource::<Settings>().next_tip, 1);
        assert!(matches!(
            app.world().resource::<NextState<GameState>>(),
            NextState::Unchanged
        ));
        app.update();
        assert!(matches!(
            app.world().resource::<NextState<GameState>>(),
            NextState::Pending(GameState::Paused)
        ));
    }

    #[test]
    fn switched_off_they_stay_shut() {
        let settings = Settings {
            show_tips: false,
            ..Settings::default()
        };
        let mut tips = Tips::default();
        tips.offer(&settings, false);
        assert!(!tips.open);
        assert!(tips.offered);
    }
}
