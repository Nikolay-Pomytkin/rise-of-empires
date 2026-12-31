//! Private, player-initiated reports. The console and this form share the
//! same transport but retain separate retries. Neither runs on telemetry.

mod delivery;
mod form;
mod picture;

use bevy::{ecs::system::NonSend, prelude::*, window::PrimaryWindow};
use bevy_egui::{egui, EguiContexts};
use protocol::feedback::{Context, MenuMode};

use crate::{
    camera::{CameraState, MainCamera},
    fog::FogOfWar,
    game_state::{GameSetupData, GameState},
    input::SelectionState,
    session::SimSession,
};
pub(super) use delivery::{Delivery, View};

#[derive(Resource, Default)]
pub struct Feedback {
    pub(crate) open: bool,
    focus: bool,
    editable: bool,
    message: String,
    image: Option<Attachment>,
    problem: Option<String>,
    stage: Stage,
}

struct Attachment {
    encoded: String,
    preview: egui::TextureHandle,
}

#[derive(Default)]
enum Stage {
    #[default]
    Writing,
    // Wait until the next frame to remove the editor and any typed text.
    Requested,
    Reading(picture::Capture, f64),
    Review(Attachment),
    Delivery(Delivery),
    Saved(String),
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Capture,
    Remove,
    Attach,
    Send,
    Edit,
    Retry,
    Close,
}

impl Feedback {
    pub(super) fn show(&mut self) {
        self.editable = matches!(self.stage, Stage::Writing);
        self.open = true;
        self.focus = true;
    }

    fn close(&mut self, commands: &mut Commands) {
        // A submitted request can still receive its receipt after closing.
        // Keep its text and preview together until confirmed or discarded.
        // Never offer to edit this pending report in a different context.
        if matches!(&self.stage, Stage::Delivery(report) if report.sending()) {
            self.open = false;
        } else if let Stage::Reading(capture, _) = std::mem::take(self).stage {
            capture.cancel(commands);
        }
    }

    fn poll(&mut self) {
        let Stage::Delivery(delivery) = &mut self.stage else {
            return;
        };
        match delivery.poll() {
            Some(Ok(id)) => {
                self.stage = Stage::Saved(id.to_owned());
                self.message.clear();
                self.image = None;
            }
            Some(Err(problem)) => self.problem = Some(problem),
            None => {}
        }
    }

    fn act(
        &mut self,
        action: Action,
        commands: &mut Commands,
        context: impl FnOnce() -> Result<Context, &'static str>,
    ) {
        self.problem = None;
        match action {
            Action::Close => self.close(commands),
            Action::Capture => self.stage = Stage::Requested,
            Action::Remove | Action::Edit => {
                if action == Action::Remove {
                    self.image = None;
                }
                self.stage = Stage::Writing;
            }
            Action::Attach => {
                if let Stage::Review(image) = std::mem::take(&mut self.stage) {
                    self.image = Some(image);
                }
            }
            Action::Send => {
                let prepared = context().and_then(|context| {
                    Delivery::prepare(
                        self.message.trim().to_owned(),
                        context,
                        self.image.as_ref().map(|image| image.encoded.clone()),
                    )
                });
                match prepared {
                    Ok(mut delivery) => {
                        delivery.send();
                        self.stage = Stage::Delivery(delivery);
                    }
                    Err(problem) => self.problem = Some(problem.to_owned()),
                }
            }
            Action::Retry => {
                if let Stage::Delivery(delivery) = &mut self.stage {
                    delivery.send();
                }
            }
        }
    }
}

pub(super) fn close(mut form: ResMut<Feedback>, mut commands: Commands) {
    if form.open {
        form.close(&mut commands);
    }
}

pub(super) fn update(
    mut commands: Commands,
    mut form: ResMut<Feedback>,
    window: Query<&Window, With<PrimaryWindow>>,
    time: Res<Time<Real>>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
) {
    form.poll();
    if !form.open
        || !matches!(form.stage, Stage::Requested)
        || !matches!(state.get(), GameState::MainMenu | GameState::Paused)
    {
        return;
    }
    let result = window
        .single()
        .ok()
        .filter(|_| can_capture(mode(state.get(), &session)))
        .ok_or("A screenshot is unavailable here.")
        .and_then(|window| picture::capture(&mut commands, window));
    match result {
        Ok(capture) => form.stage = Stage::Reading(capture, time.elapsed_secs_f64()),
        Err(problem) => {
            form.stage = Stage::Writing;
            form.problem = Some(problem.to_owned());
        }
    }
}

/// The title screen must never attach the previous match. Multiplayer and
/// replay menus carry only the build and screen, even with an active snapshot.
fn mode(state: &GameState, session: &SimSession) -> Option<MenuMode> {
    if *state == GameState::MainMenu {
        Some(MenuMode::MainMenu)
    } else if session.watching() {
        Some(MenuMode::Spectator)
    } else if session.remote {
        Some(MenuMode::Multiplayer)
    } else {
        None
    }
}

fn can_capture(mode: Option<MenuMode>) -> bool {
    matches!(mode, None | Some(MenuMode::MainMenu))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    mut commands: Commands,
    mut contexts: EguiContexts,
    mut form: ResMut<Feedback>,
    menu: Res<super::PauseMenuState>,
    images: Res<Assets<Image>>,
    time: Res<Time<Real>>,
    state: Res<State<GameState>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    setup: Res<GameSetupData>,
    selection: Res<SelectionState>,
    camera: Query<(&Transform, &CameraState), With<MainCamera>>,
    session: NonSend<SimSession>,
    fog: Option<Res<FogOfWar>>,
) {
    if !form.open {
        return;
    }
    let sheet = menu.texture(&mut contexts, &images);
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let mode = mode(state.get(), &session);
    if ctx.current_pass_index() == 0 && keyboard.just_pressed(KeyCode::Escape) {
        if matches!(form.stage, Stage::Review(_)) {
            form.stage = Stage::Writing;
        } else {
            form.close(&mut commands);
        }
        return;
    }
    if let Stage::Reading(capture, started) = &form.stage {
        let result = capture.poll();
        if result.is_none() && time.elapsed_secs_f64() - started >= 5. {
            if let Stage::Reading(capture, _) = std::mem::take(&mut form.stage) {
                capture.cancel(&mut commands);
            }
            form.problem = Some("Capture timed out. You can still send text.".to_owned());
        } else if let Some(result) = result {
            match result {
                Ok(image) => {
                    form.stage = Stage::Review(Attachment {
                        encoded: image.encoded,
                        preview: ctx.load_texture(
                            "feedback preview",
                            image.preview,
                            egui::TextureOptions::LINEAR,
                        ),
                    })
                }
                Err(problem) => {
                    form.problem = Some(problem.to_owned());
                    form.stage = Stage::Writing;
                }
            }
        }
    }
    if let Some(action) = form.draw(ctx, sheet, mode) {
        form.act(action, &mut commands, || match mode {
            Some(mode) => Ok(delivery::menu_context(mode)),
            None => View::new(&setup, &selection.selected, camera.single().ok())
                .capture(&session, fog.as_deref())
                .map(Context::Match)
                .ok_or("The match is unavailable. Try again from the main menu."),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_ignores_stale_match_and_networked_views_are_text_only() {
        let mut session = SimSession::default();
        let main = Some(MenuMode::MainMenu);
        assert_eq!(mode(&GameState::MainMenu, &session), main);
        session.remote = true;
        assert_eq!(mode(&GameState::MainMenu, &session), main);
        assert_eq!(
            mode(&GameState::Paused, &session),
            Some(MenuMode::Multiplayer)
        );
        assert!(can_capture(main) && can_capture(None));
        assert!(!can_capture(Some(MenuMode::Multiplayer)));
        assert!(!can_capture(Some(MenuMode::Spectator)));
    }

    #[test]
    fn opening_and_closing_a_draft_never_requests_a_picture_or_a_delivery() {
        let mut app = App::new();
        app.init_resource::<Feedback>()
            .insert_non_send(SimSession::default())
            .insert_resource(State::new(GameState::MainMenu))
            .init_resource::<Time<Real>>()
            .add_systems(Update, update);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let mut form = app.world_mut().resource_mut::<Feedback>();
        form.show();
        form.message = "Draft".into();
        app.update();
        let world = app.world_mut();
        assert!(matches!(world.resource::<Feedback>().stage, Stage::Writing));
        world.run_system_cached(close).unwrap();
        let form = world.resource::<Feedback>();
        assert!(!form.open && form.message.is_empty());
        assert!(matches!(form.stage, Stage::Writing));
        assert_eq!(
            world
                .query::<&bevy::render::view::screenshot::Screenshot>()
                .iter(world)
                .count(),
            0
        );
    }
}
