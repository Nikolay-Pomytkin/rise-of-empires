//! Game state management
//!
//! Handles main menu, game setup, in-game, and pause states.

use bevy::prelude::*;
use shared::{AiDifficulty, EmpireId, LeaderId, PlayerSetup, SkirmishSetup, MAX_AI_OPPONENTS};

/// Main game states
#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    MainMenu,
    /// Play menu - choose new game or load game
    PlayMenu,
    /// Game setup - empire, leader, and opponents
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
    /// How many computer opponents, and how hard they play.
    MatchSettings,
}

/// Resource to store the player's game setup choices
#[derive(Resource, Debug, Clone)]
pub struct GameSetupData {
    pub player_setup: Option<PlayerSetup>,
    pub selected_empire: Option<EmpireId>,
    pub selected_leader: Option<LeaderId>,
    /// Computer opponents in the next match, 0 to [`MAX_AI_OPPONENTS`].
    pub ai_opponents: u8,
    /// How hard every computer opponent plays.
    pub difficulty: AiDifficulty,
}

impl Default for GameSetupData {
    fn default() -> Self {
        Self {
            player_setup: None,
            selected_empire: None,
            selected_leader: None,
            ai_opponents: 1,
            difficulty: AiDifficulty::default(),
        }
    }
}

impl GameSetupData {
    /// The match the sim should start: the chosen opponents on the default map.
    pub fn skirmish_setup(&self) -> SkirmishSetup {
        SkirmishSetup::against_ai(self.ai_opponents.min(MAX_AI_OPPONENTS), self.difficulty)
    }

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

    /// Clear the empire and leader for a new setup. The opponent settings
    /// stay as the player last left them.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cultures_default_to_european_for_unknown_players() {
        let mut cultures = PlayerCultures::default();
        cultures.set(shared::PlayerId(3), shared::Culture::Asian);
        // Out of range: ignored, not a panic.
        cultures.set(shared::PlayerId(0), shared::Culture::Asian);
        cultures.set(shared::PlayerId(200), shared::Culture::Asian);

        assert_eq!(
            cultures.of(Some(shared::PlayerId(3))),
            shared::Culture::Asian
        );
        assert_eq!(
            cultures.of(Some(shared::PlayerId(2))),
            shared::Culture::European
        );
        assert_eq!(cultures.of(None), shared::Culture::European);
        assert_eq!(
            cultures.of(Some(shared::PlayerId::NEUTRAL)),
            shared::Culture::European
        );
        assert_eq!(
            cultures.of(Some(shared::PlayerId(200))),
            shared::Culture::European
        );
    }

    #[test]
    fn a_new_setup_keeps_the_opponent_settings() {
        let mut setup = GameSetupData::default();
        assert_eq!(setup.skirmish_setup().ai_count(), 1);
        assert_eq!(setup.difficulty, AiDifficulty::Medium);

        setup.select_empire(EmpireId::new("romans"));
        setup.select_leader(LeaderId::new("julius_caesar"));
        setup.ai_opponents = 5;
        setup.difficulty = AiDifficulty::Hard;
        setup.reset();

        assert!(!setup.is_ready());
        assert_eq!(
            setup.skirmish_setup(),
            SkirmishSetup::against_ai(5, AiDifficulty::Hard)
        );
        // A count past the limit never reaches the sim.
        setup.ai_opponents = 99;
        assert_eq!(setup.skirmish_setup().ai_opponents, MAX_AI_OPPONENTS);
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
/// citizens. Player 1's comes from the empire they chose; a computer
/// opponent's from the empire it was given for the match. Anyone else, and a
/// quick battle without a chosen empire, looks European.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq, Debug)]
pub struct PlayerCultures {
    /// Indexed by player id minus one.
    by_player: [shared::Culture; shared::MAX_STARTS],
}

impl PlayerCultures {
    pub fn of(&self, owner: Option<shared::PlayerId>) -> shared::Culture {
        owner
            .and_then(|player| usize::from(player.0).checked_sub(1))
            .and_then(|index| self.by_player.get(index).copied())
            .unwrap_or_default()
    }

    fn set(&mut self, player: shared::PlayerId, culture: shared::Culture) {
        if let Some(slot) = usize::from(player.0)
            .checked_sub(1)
            .and_then(|index| self.by_player.get_mut(index))
        {
            *slot = culture;
        }
    }
}

/// Keep [`PlayerCultures`] in step with the empire picked at setup and the
/// empires the opponents were given.
fn update_cultures(
    setup: Res<GameSetupData>,
    empires: Option<Res<sim::EmpireData>>,
    roster: Option<Res<crate::session::MatchRoster>>,
    mut cultures: ResMut<PlayerCultures>,
) {
    let mut next = PlayerCultures::default();
    if let Some(roster) = &roster {
        for seat in &roster.seats {
            next.set(seat.player, seat.culture);
        }
    }
    // The player's own look follows their choice even before a match starts.
    let player_one = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empires.as_ref()?.get_empire(&setup.empire))
        .map_or(shared::Culture::European, |empire| empire.culture);
    next.set(shared::PlayerId::PLAYER_1, player_one);
    if *cultures != next {
        *cultures = next;
    }
}
