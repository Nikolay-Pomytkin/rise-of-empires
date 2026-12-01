//! Game state management
//!
//! Handles main menu, game setup, in-game, and pause states.

use bevy::prelude::*;
use shared::{EmpireId, LeaderId, PlayerSetup};

/// Main game states
#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    MainMenu,
    /// Play menu - choose new game or load game
    PlayMenu,
    /// Game setup - empire and leader selection
    GameSetup,
    InGame,
    Paused,
}

/// Sub-states for game setup flow
#[derive(SubStates, Default, Debug, Clone, PartialEq, Eq, Hash)]
#[source(GameState = GameState::GameSetup)]
pub enum SetupState {
    #[default]
    EmpireSelect,
    LeaderSelect,
    MapSettings,
}

/// Resource to store the player's game setup choices
#[derive(Resource, Debug, Clone, Default)]
pub struct GameSetupData {
    pub player_setup: Option<PlayerSetup>,
    pub selected_empire: Option<EmpireId>,
    pub selected_leader: Option<LeaderId>,
}

impl GameSetupData {
    pub fn select_empire(&mut self, empire: EmpireId) {
        self.selected_empire = Some(empire);
        self.selected_leader = None; // Reset leader when empire changes
    }

    pub fn select_leader(&mut self, leader: LeaderId) {
        self.selected_leader = Some(leader.clone());
        // Create the final setup
        if let Some(empire) = &self.selected_empire {
            self.player_setup = Some(PlayerSetup::new(empire.clone(), leader));
        }
    }

    pub fn is_ready(&self) -> bool {
        self.player_setup.is_some()
    }

    pub fn reset(&mut self) {
        self.player_setup = None;
        self.selected_empire = None;
        self.selected_leader = None;
    }
}

/// Plugin for game state management
pub struct GameStatePlugin;

impl Plugin for GameStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .add_sub_state::<SetupState>()
            .init_resource::<GameSetupData>()
            .init_resource::<PlayerCultures>()
            .add_systems(Update, update_cultures)
            .add_systems(OnEnter(GameState::InGame), on_enter_game)
            .add_systems(OnExit(GameState::InGame), on_exit_game)
            .add_systems(OnEnter(GameState::GameSetup), on_enter_setup)
            .add_systems(OnExit(GameState::GameSetup), on_exit_setup)
            .add_systems(
                Update,
                // Before the pointer handler, which cancels building placement
                // on the same Esc press.
                handle_pause_input
                    .before(crate::input::handle_pointer)
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(
                Update,
                handle_unpause_input.run_if(in_state(GameState::Paused)),
            )
            // Debug: F1 to skip setup and go directly to game
            .add_systems(
                Update,
                debug_skip_setup.run_if(in_state(GameState::GameSetup)),
            );
    }
}

fn on_enter_game() {
    info!("Entering game...");
}

fn on_exit_game() {
    info!("Exiting game...");
}

fn on_enter_setup(
    mut setup_data: ResMut<GameSetupData>,
    mut next_setup_state: ResMut<NextState<SetupState>>,
) {
    info!("Entering game setup...");
    setup_data.reset();
    // Explicitly set the sub-state to EmpireSelect
    next_setup_state.set(SetupState::EmpireSelect);
}

fn on_exit_setup() {
    info!("Exiting game setup...");
}

fn handle_pause_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    placement: Res<crate::input::BuildingPlacementState>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    // While placing a building, Esc cancels placement instead of pausing.
    if keyboard.just_pressed(KeyCode::Escape) && placement.placing.is_none() {
        next_state.set(GameState::Paused);
    }
}

fn handle_unpause_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    settings_menu: Res<crate::settings::SettingsMenu>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    // With settings open, Esc closes them instead (see `ui_settings_menu`).
    if keyboard.just_pressed(KeyCode::Escape) && !settings_menu.open {
        next_state.set(GameState::InGame);
    }
}

/// Debug: Press F1 to skip setup and go directly to game
fn debug_skip_setup(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut setup_data: ResMut<GameSetupData>,
) {
    if keyboard.just_pressed(KeyCode::F1) {
        info!("DEBUG: Skipping setup, going directly to game...");
        // Set a default empire/leader so the game doesn't crash
        setup_data.selected_empire = Some(shared::EmpireId("romans".to_string()));
        setup_data.selected_leader = Some(shared::LeaderId("julius_caesar".to_string()));
        setup_data.player_setup = Some(shared::PlayerSetup::new(
            shared::EmpireId("romans".to_string()),
            shared::LeaderId("julius_caesar".to_string()),
        ));
        next_state.set(GameState::InGame);
    }
}

/// Each player's culture, which picks the look of their buildings and
/// citizens. Player 1's comes from the empire they chose; other players, and a
/// quick battle without a chosen empire, look European.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayerCultures {
    pub player_one: shared::Culture,
}

impl PlayerCultures {
    pub fn of(&self, owner: Option<shared::PlayerId>) -> shared::Culture {
        match owner {
            Some(shared::PlayerId::PLAYER_1) => self.player_one,
            _ => shared::Culture::European,
        }
    }
}

/// Keep [`PlayerCultures`] in step with the empire picked at setup.
fn update_cultures(
    setup: Res<GameSetupData>,
    empires: Option<Res<sim::EmpireData>>,
    mut cultures: ResMut<PlayerCultures>,
) {
    let player_one = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empires.as_ref()?.get_empire(&setup.empire))
        .map_or(shared::Culture::European, |empire| empire.culture);
    let next = PlayerCultures { player_one };
    if *cultures != next {
        *cultures = next;
    }
}
