//! What happens when the graphics fail in the middle of a match.
//!
//! A browser can take its 3D graphics back from a page at any time: the
//! graphics driver started over, or something else needed the memory. The
//! page can draw nothing after that, which left the player with a blank
//! window and a lost match. But the simulation knows nothing of graphics and
//! runs on, so the match is saved at that moment, in a save of its own
//! ([`RESCUED`]), and the page says what happened and how to carry on
//! (`client/index.html`).
//!
//! On the desktop the game closes when the renderer reports an error. The
//! match is saved first there too, and a message box says so
//! (`trouble.rs`).

use bevy::prelude::*;
use bevy::render::error_handler::{RenderError, RenderErrorHandler, RenderErrorPolicy};

use crate::game_state::{GameSetupData, GameState};
use crate::save_load::{can_be_kept, save_match, SaveFrom, SaveGameEvent, SaveReport};
use crate::session::SimSession;
use crate::telemetry::Telemetry;

/// The save a match goes into when its graphics fail. The quick save is left
/// as it was.
pub const RESCUED: &str = "Rescued match";
pub(crate) const LESSON: &str = "Rescued tutorial";

fn rescue_name(setup: &GameSetupData) -> &'static str {
    if setup.tutorial {
        LESSON
    } else {
        RESCUED
    }
}

pub struct GraphicsLossPlugin;

impl Plugin for GraphicsLossPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Graphics>()
            .insert_resource(RenderErrorHandler(stop_drawing))
            .add_systems(
                Update,
                (rescue.before(save_match), say_so.after(save_match)),
            );
        #[cfg(all(target_arch = "wasm32", not(test)))]
        app.add_systems(PreUpdate, page::watch);
    }
}

/// How the graphics are.
#[derive(Resource, Default, Clone, Copy, Debug, PartialEq, Eq)]
enum Graphics {
    #[default]
    Working,
    /// They are gone, and nothing has been done about it yet.
    Failed,
    /// The match is being saved, if there is one to save.
    Rescuing,
    /// All that can be done is done.
    GivenUp,
}

/// The renderer reported an error, and asks again every frame from then on
/// what to do about it.
fn stop_drawing(_: &RenderError, world: &mut World, _: &mut World) -> RenderErrorPolicy {
    let mut graphics = world.resource_mut::<Graphics>();
    if *graphics == Graphics::Working {
        *graphics = Graphics::Failed;
    }
    RenderErrorPolicy::StopRendering
}

/// Save the match, and stop it: it can't be seen going on.
fn rescue(
    mut graphics: ResMut<Graphics>,
    setup: Res<GameSetupData>,
    session: NonSend<SimSession>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut telemetry: ResMut<Telemetry>,
    mut saves: MessageWriter<SaveGameEvent>,
) {
    if *graphics != Graphics::Failed {
        return;
    }
    *graphics = Graphics::Rescuing;
    telemetry.push_error("graphics", "The graphics failed");
    if can_be_kept(&session, &setup, SaveFrom::Rescue) {
        saves.write(SaveGameEvent {
            name: rescue_name(&setup).to_owned(),
            from: SaveFrom::Rescue,
        });
    }
    if *state.get() == GameState::InGame {
        next_state.set(GameState::Paused);
    }
}

/// Tell the player: on the page in a browser. On the desktop the game's own
/// window shows nothing any more, so a message box tells them, and the game
/// closes.
fn say_so(
    setup: Res<GameSetupData>,
    session: NonSend<SimSession>,
    mut graphics: ResMut<Graphics>,
    report: Res<SaveReport>,
    mut exit: MessageWriter<AppExit>,
) {
    if *graphics != Graphics::Rescuing {
        return;
    }
    *graphics = Graphics::GivenUp;
    let saved = report.rescued == Some(true);
    let name = rescue_name(&setup);
    let campaign = saved
        && session
            .runtime
            .as_ref()
            .and_then(|r| r.encounter())
            .is_some();
    if campaign {
        error!("The graphics failed. The battle is saved under Conquest / Continue.");
    } else if saved {
        error!("The graphics failed. The match is saved as \"{name}\".");
    } else {
        error!("The graphics failed.");
    }
    #[cfg(all(target_arch = "wasm32", not(test)))]
    {
        let _ = &mut exit;
        page::tell(saved, campaign, setup.tutorial);
    }
    #[cfg(not(all(target_arch = "wasm32", not(test))))]
    exit.write(AppExit::error());
    #[cfg(not(target_arch = "wasm32"))]
    crate::trouble::tell(&crate::trouble::graphics_failed(
        saved.then_some(name),
        campaign,
    ));
}

#[cfg(all(target_arch = "wasm32", not(test)))]
mod page {
    use std::sync::atomic::{AtomicBool, Ordering};

    use bevy::prelude::*;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    use super::Graphics;

    static TAKEN: AtomicBool = AtomicBool::new(false);

    /// Listen to the canvas, once there is one, for the browser taking the
    /// graphics back. wgpu doesn't notice: every call it makes then does
    /// nothing, and says nothing.
    pub(super) fn watch(mut graphics: ResMut<Graphics>, mut listening: Local<bool>) {
        if !*listening {
            *listening = listen().is_some();
        }
        if *graphics == Graphics::Working && TAKEN.load(Ordering::Relaxed) {
            *graphics = Graphics::Failed;
        }
    }

    fn listen() -> Option<()> {
        let document = web_sys::window()?.document()?;
        let canvas = document.query_selector("canvas").ok()??;
        let taken = Closure::<dyn FnMut()>::new(|| TAKEN.store(true, Ordering::Relaxed));
        canvas
            .add_event_listener_with_callback("webglcontextlost", taken.as_ref().unchecked_ref())
            .ok()?;
        // The canvas is there for as long as the game is.
        taken.forget();
        Some(())
    }

    /// The page shows what happened, and whether a match was saved.
    pub(super) fn tell(saved: bool, campaign: bool, tutorial: bool) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let with = web_sys::CustomEventInit::new();
        with.set_detail(&if campaign {
            "conquest".into()
        } else if saved && tutorial {
            "tutorial".into()
        } else {
            saved.into()
        });
        if let Ok(event) =
            web_sys::CustomEvent::new_with_event_init_dict("game-graphics-lost", &with)
        {
            let _ = window.dispatch_event(&event);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;
    use shared::{AiDifficulty, SkirmishSetup};

    /// A game in a match (or, without one, on the main menu) whose saves are
    /// only asked for, and what it has asked for.
    fn game(playing: bool) -> App {
        let mut session = SimSession::default();
        if playing {
            session.start_skirmish(20, 31, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
        }
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .insert_state(if playing {
                GameState::InGame
            } else {
                GameState::MainMenu
            })
            .add_message::<SaveGameEvent>()
            .init_resource::<Graphics>()
            .init_resource::<GameSetupData>()
            .init_resource::<SaveReport>()
            .init_resource::<Telemetry>()
            .insert_non_send(session)
            .add_systems(Update, (rescue, say_so).chain());
        app
    }

    fn asked(app: &mut App) -> Vec<String> {
        let mut saves = app.world_mut().resource_mut::<Messages<SaveGameEvent>>();
        saves.drain().map(|save| save.name).collect()
    }

    fn closing(app: &App) -> bool {
        !app.world().resource::<Messages<AppExit>>().is_empty()
    }

    #[test]
    fn a_match_whose_graphics_fail_is_saved_once_and_stopped() {
        let mut app = game(true);
        app.update();
        assert!(asked(&mut app).is_empty() && !closing(&app));

        *app.world_mut().resource_mut::<Graphics>() = Graphics::Failed;
        app.update();
        assert_eq!(asked(&mut app), [RESCUED]);
        assert!(closing(&app));
        app.update();
        assert!(asked(&mut app).is_empty(), "only once");
        assert_eq!(
            *app.world().resource::<State<GameState>>().get(),
            GameState::Paused
        );
    }

    #[test]
    fn a_rescued_lesson_leaves_the_other_rescue_and_quick_save_alone() {
        let mut app = game(true);
        app.world_mut()
            .resource_mut::<GameSetupData>()
            .start_tutorial(0);
        *app.world_mut().resource_mut::<Graphics>() = Graphics::Failed;
        app.update();
        assert_eq!(asked(&mut app), [LESSON]);
        assert!(closing(&app));
    }

    #[test]
    fn without_a_match_there_is_nothing_to_save() {
        let mut app = game(false);
        *app.world_mut().resource_mut::<Graphics>() = Graphics::Failed;
        app.update();
        assert!(asked(&mut app).is_empty());
        assert!(closing(&app));
    }

    #[test]
    fn an_error_from_the_renderer_stops_it_for_good() {
        let mut world = World::new();
        world.init_resource::<Graphics>();
        let error = RenderError {
            ty: bevy::render::error_handler::ErrorType::DeviceLost,
            description: String::new(),
            source: None,
        };
        for expected in [Graphics::Failed, Graphics::Rescuing, Graphics::GivenUp] {
            if expected != Graphics::Failed {
                *world.resource_mut::<Graphics>() = expected;
            }
            let policy = stop_drawing(&error, &mut world, &mut World::new());
            assert!(matches!(policy, RenderErrorPolicy::StopRendering));
            assert_eq!(*world.resource::<Graphics>(), expected);
        }
    }
}
