//! The pause menu. Only a local match stops while the menu is open.

mod crown;

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiTextureHandle};

use crate::game_state::GameState;
use crate::save_load::{SaveFrom, SaveGameEvent, SaveReport, AUTOSAVE_MINUTES};
use crown::{Action, Menu, Mode};
use protocol::telemetry::MatchExit;

/// How long the line saying a quick save was made stays, in seconds.
const NOTE_SECONDS: f32 = 4.0;

/// What the Quick Save button does, for its tooltip.
fn quick_save_hint(autosave: bool) -> String {
    let mut hint = "Save at once, over the last quick save.".to_owned();
    if autosave {
        hint.push_str(&format!(
            "\nThe match is also saved there every {AUTOSAVE_MINUTES} minutes."
        ));
    }
    hint
}

/// State for the pause menu UI
#[derive(Resource, Default)]
pub struct PauseMenuState {
    art: Option<Handle<Image>>,
    /// The last save notification and whether the save succeeded.
    pub save_message: Option<(String, bool)>,
    /// How long the line stays, in seconds.
    pub message_timer: f32,
    /// Asking whether the player means to resign; Esc takes the question
    /// back (`game_state::handle_unpause_input`).
    pub resigning: bool,
}

impl PauseMenuState {
    pub(crate) fn texture(
        &self,
        contexts: &mut EguiContexts,
        images: &Assets<Image>,
    ) -> Option<bevy_egui::egui::TextureId> {
        self.art
            .as_ref()
            .filter(|art| images.contains(art.id()))
            .map(|art| contexts.add_image(EguiTextureHandle::Weak(art.id())))
    }

    /// Load the sheet, once per client.
    pub(super) fn load(&mut self, server: &AssetServer) {
        self.art
            .get_or_insert_with(|| server.load("menu/pause.png"));
    }
}

/// Start the small sheet during match loading, once per client. The menu
/// can still be used before the image arrives or if the download fails.
pub(super) fn prepare(mut menu: ResMut<PauseMenuState>, server: Res<AssetServer>) {
    menu.load(&server);
    menu.resigning = false;
    menu.save_message = None;
}

#[allow(clippy::too_many_arguments)]
pub fn ui_pause_menu(
    mut contexts: EguiContexts,
    mut campaign: ResMut<crate::conquest::Conquest>,
    mut next_state: ResMut<NextState<GameState>>,
    mut exit: MessageWriter<AppExit>,
    (mut menu_state, mut feedback): (ResMut<PauseMenuState>, ResMut<super::feedback::Feedback>),
    mut saves: ResMut<super::SavesMenu>,
    mut save_events: MessageWriter<SaveGameEvent>,
    mut report: ResMut<SaveReport>,
    settings: Res<crate::settings::Settings>,
    time: Res<Time>,
    mut settings_menu: ResMut<crate::settings::SettingsMenu>,
    setup: Res<crate::game_state::GameSetupData>,
    mut session: bevy::ecs::system::NonSendMut<crate::session::SimSession>,
    mut history: ResMut<super::ProfileScreen>,
    (roster, mut telemetry): (
        Res<crate::session::MatchRoster>,
        ResMut<crate::telemetry::Telemetry>,
    ),
    images: Res<Assets<Image>>,
) {
    if feedback.open {
        return;
    }
    // A match on a server goes on behind this menu, and is the server's to
    // keep: there is nothing here to save or to load over it.
    if campaign.dialog_open() {
        let sheet = menu_state.texture(&mut contexts, &images);
        let Ok(ctx) = contexts.ctx_mut() else { return };
        campaign.pause_dialog(ctx, &mut save_events, &mut report, sheet);
        return;
    }
    let remote = session.remote;
    // A replay is watched: nothing to save, load or resign, and it is left
    // for its match's entry in the match history, on the Profile page.
    let replay = session.watching.as_ref().map(|playback| playback.entry);
    // The tutorial is led by the hand from its first step: a save of it
    // would be a match with nobody leading.
    let mode = if replay.is_some() {
        Mode::Replay
    } else if remote {
        Mode::Multiplayer
    } else if campaign.in_battle() {
        Mode::Conquest
    } else if setup.tutorial {
        Mode::Tutorial
    } else {
        Mode::Single
    };
    // How the Quick Save button's save went.
    if let Some(went) = report.quick.take() {
        if campaign.leaving() && went.is_ok() {
            telemetry.leave(MatchExit::Menu);
            next_state.set(GameState::MainMenu);
            return;
        }
        menu_state.save_message = Some(match went {
            Ok(()) => ("Quick saved".to_owned(), true),
            Err(why) => (format!("The match could not be saved: {why}."), false),
        });
        menu_state.message_timer = NOTE_SECONDS;
    }
    // Update message timer
    if menu_state.save_message.is_some() {
        menu_state.message_timer -= time.delta_secs();
        if menu_state.message_timer <= 0.0 {
            menu_state.save_message = None;
        }
    }

    // Resigning is for a player still in the match, and not the tutorial's:
    // that one is led step by step.
    let playing = session
        .current
        .as_ref()
        .and_then(|snapshot| snapshot.players.iter().find(|p| p.id == session.player))
        .is_some_and(|player| player.status == shared::PlayerStatus::Playing);
    let may_resign = playing && matches!(mode, Mode::Single | Mode::Conquest | Mode::Multiplayer);
    if !may_resign {
        menu_state.resigning = false;
    }

    let atlas = menu_state.texture(&mut contexts, &images);
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let menu = Menu {
        mode,
        desktop: !cfg!(target_arch = "wasm32"),
        can_resign: may_resign,
        confirming: menu_state.resigning,
        autosave: settings.autosave,
        empire: roster
            .seats
            .iter()
            .find(|seat| seat.player == session.player)
            .map_or("", |seat| seat.empire.as_str()),
        map: session
            .info
            .as_ref()
            .map_or(setup.map, |info| info.setup().map)
            .label(),
        clock: super::top_bar::clock_label(session.tick() / u64::from(session.tick_rate.max(1))),
    };

    let Some(action) = menu.show(ctx, atlas, menu_state.save_message.as_ref()) else {
        return;
    };
    menu_state.save_message = None;
    match action {
        Action::Resume => next_state.set(GameState::InGame),
        Action::Quick => {
            save_events.write(SaveGameEvent::quick(SaveFrom::Quick));
        }
        Action::Save | Action::Load if mode == Mode::Conquest => {
            report.saved = None;
            campaign.open_archive(action == Action::Save);
        }
        Action::Save => saves.open_to_save(),
        Action::Load => saves.open_to_load(),
        Action::Settings => settings_menu.open = true,
        Action::Feedback => feedback.show(),
        Action::Resign => menu_state.resigning = true,
        Action::Cancel => menu_state.resigning = false,
        Action::Confirm => {
            menu_state.resigning = false;
            session.enqueue(shared::GameCommand::Resign);
            next_state.set(GameState::InGame);
        }
        Action::Leave if mode == Mode::Conquest => {
            campaign.save_and_leave();
            save_events.write(SaveGameEvent::quick(SaveFrom::Quick));
        }
        Action::Leave => {
            if let Some(entry) = replay {
                history.open_after_match(entry);
            } else {
                telemetry.leave(MatchExit::Menu);
            }
            next_state.set(GameState::MainMenu);
        }
        Action::Exit => {
            telemetry.leave(MatchExit::Desktop);
            exit.write(AppExit::Success);
        }
    }
}
