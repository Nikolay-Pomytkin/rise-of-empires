//! Game state management
//!
//! Handles main menu, game setup, in-game, and pause states.

use bevy::prelude::*;
use shared::{
    AiDifficulty, EmpireId, LeaderId, MapKind, Opening, PlayerSetup, Ruler, SkirmishSetup,
    VictoryCondition, MAX_AI_OPPONENTS,
};

/// Main game states
#[derive(States, Default, Debug, Clone, PartialEq, Eq, Hash)]
pub enum GameState {
    #[default]
    MainMenu,
    /// Multiplayer: connect to a server, then find or host a lobby
    Multiplayer,
    /// Game setup - empire, leader, and opponents
    GameSetup,
    /// Single-player campaign, including its setup and strategic map.
    Conquest,
    /// A later part of the tutorial: the town it starts from is being built
    /// under the loading note, and its match begins once that stands
    /// (`ui::tutorial::TownPlugin`).
    Preparing,
    InGame,
    Paused,
    /// The player's profile: their account and their match history, from
    /// the game's server (`ui::profile_screen`).
    Profile,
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
    /// The kind of map to generate.
    pub map: MapKind,
    /// Where starting cities sit relative to the water, for every empire.
    pub opening: Opening,
    /// The player's colour, an index into `render::TEAM_RGB`.
    pub color: u8,
    /// How the match is won.
    pub victory: VictoryCondition,
    pub rules: shared::MatchRules,
    /// Whether buildings ask for what they require (a wonder's farms,
    /// cities or army: `shared::Requirement`). On unless switched off.
    pub requirements: bool,
    /// Whether the match has goals (`assets/data/goals.roe`: "Three
    /// cities: 200 gold"). On unless switched off.
    pub goals: bool,
    /// The seed of the next match: its map and its opponents' temperaments
    /// follow from it. Rolled afresh for every match (see
    /// [`Self::roll_seed`]), before the settings screen previews the map.
    pub seed: u64,
    /// The next match is the tutorial (`ui::tutorial`): its own map, seed,
    /// empire and peaceful rival, whatever the rest says. Every other way
    /// into a match clears it.
    pub tutorial: bool,
    /// The part of the tutorial it starts with, an index into
    /// `ui::tutorial`'s: the later ones start from a town built for them.
    pub tutorial_part: usize,
    /// The next match was started from Quick Battle, not a custom setup.
    pub quick_battle: bool,
    /// The quick battle that comes next, once it is rolled.
    pub rolled: Option<Rolled>,
}

/// A quick battle that hasn't begun: on which map, in which colour, and who
/// the player leads. Rolled before anyone asks for it, so that the browser
/// can fetch what it begins with (`shipped_assets::ahead`).
#[derive(Debug, Clone)]
pub struct Rolled {
    seed: u64,
    color: u8,
    choices: std::sync::Arc<[Ruler]>,
    index: usize,
}

impl Rolled {
    fn new(empires: &sim::EmpireData, roll: u64) -> Self {
        let choices = rulers(empires);
        Self {
            seed: random_u64(),
            color: (random_u64() % crate::render::TEAM_RGB.len() as u64) as u8,
            index: (roll % choices.len().max(1) as u64) as usize,
            choices: choices.into(),
        }
    }

    pub(crate) fn ruler(&self) -> Option<&Ruler> {
        self.choices.get(self.index)
    }

    /// Browse in campaign order without changing the waiting map or colour.
    pub(crate) fn cycle(&mut self, by: isize) {
        self.index =
            (self.index as isize + by).rem_euclid(self.choices.len().max(1) as isize) as usize;
    }

    #[cfg(any(target_arch = "wasm32", test))]
    pub fn preload_key(&self) -> (u64, usize) {
        (self.seed, self.index)
    }
}

/// The tutorial's map, always the same: open land, the player in the
/// British Empire under Elizabeth, and one peaceful rival, China under Qin
/// Shi Huang.
pub const TUTORIAL_SEED: u64 = 1_840_617;
const TUTORIAL_EMPIRE: &str = "british";
const TUTORIAL_LEADER: &str = "elizabeth";
const TUTORIAL_RIVAL: (&str, &str) = ("chinese", "qin_shi_huang");

impl Default for GameSetupData {
    fn default() -> Self {
        Self {
            player_setup: None,
            selected_empire: None,
            selected_leader: None,
            ai_opponents: 1,
            difficulty: AiDifficulty::default(),
            map: MapKind::default(),
            opening: Opening::Random,
            color: 0,
            victory: VictoryCondition::default(),
            rules: shared::MatchRules::default(),
            requirements: true,
            goals: true,
            seed: random_u64(),
            tutorial: false,
            tutorial_part: 0,
            quick_battle: false,
            rolled: None,
        }
    }
}

impl GameSetupData {
    /// The match the sim should start: the chosen opponents on the chosen
    /// map, the player leading the empire and leader they chose.
    pub fn skirmish_setup(&self) -> SkirmishSetup {
        if self.tutorial {
            let ruler = |(empire, leader)| shared::Ruler {
                empire: EmpireId::new(empire),
                leader: LeaderId::new(leader),
            };
            let me = (TUTORIAL_EMPIRE, TUTORIAL_LEADER);
            return SkirmishSetup {
                map: MapKind::Open,
                rulers: [me, TUTORIAL_RIVAL].map(|who| Some(ruler(who))).into(),
                // Rewards out of nowhere would only puzzle a first match.
                goals: false,
                ..SkirmishSetup::against_ai(1, AiDifficulty::Peaceful)
            };
        }
        let ruler = self.player_setup.as_ref().map(|setup| shared::Ruler {
            empire: setup.empire.clone(),
            leader: setup.leader.clone(),
        });
        SkirmishSetup {
            map: self.map,
            opening: self.opening,
            victory: self.victory,
            rules: self.rules,
            requirements: self.requirements,
            goals: self.goals,
            rulers: ruler.into_iter().map(Some).collect(),
            ..SkirmishSetup::against_ai(self.ai_opponents.min(MAX_AI_OPPONENTS), self.difficulty)
        }
    }

    /// The seed the next match plays: the tutorial's own, or the one rolled.
    pub fn match_seed(&self) -> u64 {
        if self.tutorial {
            TUTORIAL_SEED
        } else {
            self.seed
        }
    }

    /// Set the next match up as the tutorial from its part `part`, in the
    /// first colour. The player leads its empire, so the roster and the art
    /// follow.
    pub fn start_tutorial(&mut self, part: usize) {
        self.tutorial = true;
        self.tutorial_part = part;
        self.quick_battle = false;
        self.color = 0;
        let empire = EmpireId::new(TUTORIAL_EMPIRE);
        let leader = LeaderId::new(TUTORIAL_LEADER);
        self.selected_empire = Some(empire.clone());
        self.selected_leader = Some(leader.clone());
        self.player_setup = Some(PlayerSetup::new(empire, leader));
    }

    pub fn select_empire(&mut self, empire: EmpireId) {
        self.selected_empire = Some(empire);
        self.selected_leader = None;
        self.player_setup = None;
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

    /// A single roll for the title screen, the browser preload and the match.
    pub(crate) fn quick_roll(&mut self, empires: &sim::EmpireData) -> &mut Rolled {
        self.rolled
            .get_or_insert_with(|| Rolled::new(empires, random_u64()))
    }

    /// Use the waiting quick battle, or roll one if there was no preview.
    pub fn choose_random_empire(&mut self, empires: &sim::EmpireData) {
        self.tutorial = false;
        self.quick_battle = true;
        let rolled = self
            .rolled
            .take()
            .unwrap_or_else(|| Rolled::new(empires, random_u64()));
        (self.seed, self.color) = (rolled.seed, rolled.color);
        if let Some(setup) = rolled.ruler() {
            self.select_empire(setup.empire.clone());
            self.select_leader(setup.leader.clone());
        }
    }

    /// The match Quick Battle will start.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn next_quick_battle(&mut self, empires: &sim::EmpireData) -> Self {
        self.quick_roll(empires);
        let mut next = self.clone();
        next.choose_random_empire(empires);
        next
    }

    /// A match set up elsewhere is being entered (a saved one carried on):
    /// the player leads `ruler` in it, which the HUD and the loading note
    /// read from here. What was last chosen for a new match (map, opponents,
    /// colour) stays as it was.
    pub fn lead(&mut self, ruler: Option<&shared::Ruler>) {
        self.tutorial = false;
        self.quick_battle = false;
        self.player_setup =
            ruler.map(|ruler| PlayerSetup::new(ruler.empire.clone(), ruler.leader.clone()));
    }

    /// Clear the empire and leader for a new setup, and roll the next
    /// match's seed. The opponent settings stay as the player last left
    /// them.
    pub fn reset(&mut self) {
        self.tutorial = false;
        self.quick_battle = false;
        self.player_setup = None;
        self.selected_empire = None;
        self.selected_leader = None;
        self.roll_seed();
    }

    /// Give the next match a seed of its own, so no two matches share a map
    /// or the same opponents. Chosen here, outside the sim, which then plays
    /// the whole match from it deterministically.
    pub fn roll_seed(&mut self) {
        self.seed = random_u64();
    }
}

/// Empire name order, then each empire's leaders in their published order.
pub(crate) fn rulers(data: &sim::EmpireData) -> Vec<Ruler> {
    data.all_empires()
        .into_iter()
        .flat_map(|empire| {
            empire.leaders.iter().map(|leader| Ruler {
                empire: empire.id.clone(),
                leader: leader.id.clone(),
            })
        })
        .collect()
}

/// A fresh random number for choices outside the sim: a quick battle's
/// empire, a match's seed. Never for anything the sim decides once a match
/// is running, which must follow from the seed alone.
pub(crate) fn random_u64() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        // 53 random bits from the browser.
        (js_sys::Math::random() * (1u64 << 53) as f64) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::{BuildHasher, Hasher};
        // Each RandomState gets fresh random keys.
        std::collections::hash_map::RandomState::new()
            .build_hasher()
            .finish()
    }
}

/// Plugin for game state management
pub struct GameStatePlugin;

impl Plugin for GameStatePlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<GameState>()
            .init_resource::<GameSetupData>()
            .init_resource::<PlayerCultures>()
            .add_systems(Update, update_cultures)
            .add_systems(OnEnter(GameState::InGame), on_enter_game)
            .add_systems(OnExit(GameState::InGame), on_exit_game)
            .add_systems(
                Update,
                // Before the pointer handler, which cancels building placement
                // on the same Esc press, and the console, which closes on it.
                handle_pause_input
                    .before(crate::input::handle_pointer)
                    .before(crate::ui::toggle_console)
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(
                Update,
                handle_unpause_input.run_if(in_state(GameState::Paused)),
            )
            // Debug: F1 to skip setup and go directly to game
            .add_systems(
                Update,
                debug_skip_setup
                    .run_if(in_state(GameState::GameSetup).and_then(crate::ui::saves_closed)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_belongs_to_feedback_before_it_can_resume_the_match() {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::ui::Feedback>()
            .init_resource::<crate::ui::SavesMenu>()
            .init_resource::<crate::ui::PauseMenuState>()
            .init_resource::<crate::settings::SettingsMenu>()
            .init_resource::<NextState<GameState>>()
            .add_systems(Update, handle_unpause_input);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.world_mut().resource_mut::<crate::ui::Feedback>().open = true;
        app.update();
        assert!(matches!(
            app.world().resource::<NextState<GameState>>(),
            NextState::Unchanged
        ));
        app.world_mut().resource_mut::<crate::ui::Feedback>().open = false;
        app.update();
        assert!(matches!(
            app.world().resource::<NextState<GameState>>(),
            NextState::Pending(GameState::InGame)
        ));
    }

    #[test]
    fn quick_battles_can_lead_every_empire_under_every_leader() {
        let empires = sim::load_empire_data();
        let mut seen = std::collections::BTreeSet::new();
        for roll in 0..200u64 {
            let rolled = Rolled::new(&empires, roll);
            let setup = rolled.ruler().expect("an empire");
            // The leader belongs to the empire.
            assert!(empires
                .get_leaders_for_empire(&setup.empire)
                .iter()
                .any(|leader| leader.id == setup.leader));
            seen.insert(setup.leader.0.clone());
        }
        let leaders: usize = empires.all_empires().iter().map(|e| e.leaders.len()).sum();
        assert_eq!(seen.len(), leaders);
        // No empires: nothing to pick.
        assert!(Rolled::new(&sim::EmpireData::default(), 7)
            .ruler()
            .is_none());

        let mut data = GameSetupData::default();
        data.choose_random_empire(&empires);
        assert!(data.is_ready());
    }

    #[test]
    fn browsing_wraps_through_every_ruler_and_only_changes_the_waiting_leader() {
        let empires = sim::load_empire_data();
        let mut data = GameSetupData::default();
        let before = data.next_quick_battle(&empires);
        let first = data.quick_roll(&empires).ruler().cloned();
        let mut seen = std::collections::HashSet::new();
        for _ in rulers(&empires) {
            let roll = data.quick_roll(&empires);
            assert!(seen.insert(roll.ruler().unwrap().clone()));
            roll.cycle(1);
        }
        let roll = data.quick_roll(&empires);
        assert_eq!(roll.ruler(), first.as_ref());
        roll.cycle(-1);
        let picked = roll.ruler().cloned();
        assert_ne!(picked, first);
        assert!(!data.is_ready() && !data.quick_battle);
        let preview = data.next_quick_battle(&empires);
        assert_eq!((preview.seed, preview.color), (before.seed, before.color));
        data.choose_random_empire(&empires);
        assert_eq!(data.skirmish_setup().rulers[0], picked);
        assert_eq!(data.skirmish_setup(), preview.skirmish_setup());
        assert_eq!((data.seed, data.color), (preview.seed, preview.color));
        assert!(data.quick_battle && !data.tutorial && data.rolled.is_none());
    }

    #[test]
    fn the_quick_battle_known_before_it_is_asked_for_is_the_one_that_comes() {
        let empires = sim::load_empire_data();
        let what = |data: &GameSetupData| {
            let ruler = data.player_setup.as_ref();
            let ruler = ruler.map(|setup| (setup.empire.clone(), setup.leader.clone()));
            (data.match_seed(), data.color, ruler)
        };
        let mut data = GameSetupData::default();
        let before = what(&data);
        let next = what(&data.next_quick_battle(&empires));
        assert_eq!(what(&data.next_quick_battle(&empires)), next);
        assert_eq!(what(&data), before, "nothing has begun yet");
        // Whatever else the player looks at meanwhile.
        data.start_tutorial(0);
        data.reset();
        data.ai_opponents = 3;
        data.choose_random_empire(&empires);
        assert_eq!(what(&data), next);
        // The one after it is another.
        assert_ne!(what(&data.next_quick_battle(&empires)).0, next.0);
    }

    #[test]
    fn every_match_gets_a_seed_of_its_own() {
        let empires = sim::load_empire_data();
        let mut data = GameSetupData::default();
        let mut seeds = vec![data.seed];
        // A new setup, a quick battle, and another setup after that.
        data.reset();
        seeds.push(data.seed);
        data.choose_random_empire(&empires);
        seeds.push(data.seed);
        data.reset();
        seeds.push(data.seed);
        // Choosing an empire, a leader or the opponents keeps the seed: the
        // settings screen has already shown its map.
        data.select_empire(EmpireId::new("romans"));
        data.select_leader(LeaderId::new("julius_caesar"));
        data.ai_opponents = 5;
        assert_eq!(data.seed, seeds[3]);

        seeds.sort_unstable();
        seeds.dedup();
        assert_eq!(seeds.len(), 4, "seeds repeat");
    }

    #[test]
    fn every_map_uses_the_chosen_opening_without_rerolling_the_seed() {
        let mut data = GameSetupData::default();
        assert_eq!(data.map, MapKind::Islands);
        assert_eq!(data.opening, Opening::Random);
        let seed = data.match_seed();
        for map in MapKind::CHOICES {
            data.map = map;
            for opening in Opening::ALL {
                data.opening = opening;
                let setup = data.skirmish_setup();
                assert_eq!((setup.map, setup.opening), (map, opening));
                assert_eq!(data.match_seed(), seed);
            }
        }
    }

    #[test]
    fn the_tutorial_is_its_own_match_and_ends_with_it() {
        let empires = sim::load_empire_data();
        let mut data = GameSetupData::default();
        data.ai_opponents = 4;
        data.difficulty = AiDifficulty::Hard;
        data.start_tutorial(1);
        assert_eq!(data.tutorial_part, 1);
        let setup = data.skirmish_setup();
        assert_eq!(setup.map, MapKind::Open);
        assert_eq!(setup.ai_count(), 1);
        assert_eq!(setup.difficulty, AiDifficulty::Peaceful);
        assert!(!setup.goals);
        assert!(GameSetupData::default().skirmish_setup().goals);
        assert_eq!(data.match_seed(), TUTORIAL_SEED);
        // The player leads an empire and leader that exist.
        let ruler = setup.rulers[0].clone().expect("a ruler");
        let empire = empires.get_empire(&ruler.empire).expect("the empire");
        assert!(empire
            .leaders
            .iter()
            .any(|leader| leader.id == ruler.leader));
        assert_eq!(
            data.player_setup.as_ref().map(|p| &p.empire),
            Some(&ruler.empire)
        );
        // Its rival is always China under Qin Shi Huang, whoever the seed
        // would deal, and the panels say so.
        let seed = data.match_seed();
        let rival = sim::rulers_of(&setup, seed, &empires)[1].clone();
        let rival = rival.expect("the rival leads an empire");
        assert_eq!(rival.empire.0, "chinese");
        assert_eq!(rival.leader.0, "qin_shi_huang");
        let roster = crate::session::MatchRoster::build(&setup, seed, &empires);
        assert_eq!(roster.seats[1].leader, "Qin Shi Huang");
        let anyone = SkirmishSetup {
            rulers: vec![setup.rulers[0].clone()],
            ..setup
        };
        assert_ne!(sim::rulers_of(&anyone, seed, &empires)[1], Some(rival));

        // A quick battle after it is a quick battle again, with the
        // opponents the player left set.
        data.choose_random_empire(&empires);
        assert!(!data.tutorial);
        assert_eq!(data.skirmish_setup().ai_count(), 4);
        assert_eq!(data.skirmish_setup().difficulty, AiDifficulty::Hard);
        assert_eq!(data.match_seed(), data.seed);
        data.start_tutorial(0);
        data.reset();
        assert!(!data.tutorial);
    }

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
        setup.map = MapKind::Riverlands;
        setup.opening = Opening::Inland;
        setup.reset();

        assert!(!setup.is_ready());
        assert_eq!(
            setup.skirmish_setup(),
            SkirmishSetup {
                map: MapKind::Riverlands,
                opening: Opening::Inland,
                ..SkirmishSetup::against_ai(5, AiDifficulty::Hard)
            }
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

pub(crate) fn handle_pause_input(
    keyboard: Res<ButtonInput<KeyCode>>,
    placement: Res<crate::input::BuildingPlacementState>,
    input: Res<crate::input::InputState>,
    console: Res<crate::ui::DevConsole>,
    chat: Res<crate::ui::ChatBox>,
    mut tips: ResMut<crate::ui::Tips>,
    mut settings: ResMut<crate::settings::Settings>,
    news: Res<crate::ui::BattleNews>,
    session: NonSend<crate::session::SimSession>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    // While placing a building, Esc cancels placement instead of pausing;
    // in the catalog, it returns to the building grid; over a tree of
    // research, it closes that;
    // armed for an attack-move or a patrol, it disarms; in a right-button drag, it
    // calls that off; with the console or the chat
    // open, it closes that, and the tips and the tutorial's plaques too.
    // Over the end of the match it does nothing; a replay has no such
    // screen (its controls tell the end), so there it pauses.
    if keyboard.just_pressed(KeyCode::Escape)
        && placement.placing.is_none()
        && placement.catalog_focus.is_none()
        && placement.research_tree.is_none()
        && input.armed.is_none()
        && input.missile.is_none()
        && input.right_press.is_none()
        && !console.open
        && !chat.open
    {
        // Esc belongs to chat or an order first in a live match. Do not
        // dismiss a tip or pause in the same press as cancelling one.
        if tips.open {
            tips.close(&mut settings);
        } else if !tips.holds() && (!news.ending_shown() || session.watching()) {
            next_state.set(GameState::Paused);
        }
    }
}

fn handle_unpause_input(
    feedback: Option<Res<crate::ui::Feedback>>,
    report: Option<Res<crate::save_load::SaveReport>>,
    campaign: Option<Res<crate::conquest::Conquest>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    settings_menu: Res<crate::settings::SettingsMenu>,
    saves_menu: Res<crate::ui::SavesMenu>,
    mut pause_menu: ResMut<crate::ui::PauseMenuState>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    if !keyboard.just_pressed(KeyCode::Escape)
        || report.is_some_and(|r| r.loading)
        || feedback.is_some_and(|form| form.open)
    {
        return;
    }
    // Asked whether to resign: Esc is "no".
    if pause_menu.resigning {
        pause_menu.resigning = false;
        return;
    }
    // With settings or the list of saves open, Esc closes them instead (see
    // `ui_settings_menu`, `ui_saves_menu`).
    if !settings_menu.open && !saves_menu.is_open() && !campaign.is_some_and(|c| c.dialog_open()) {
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
        setup_data.reset();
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
pub(crate) fn update_cultures(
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
    // Before a match there is no roster: the player's own look follows the
    // empire they are choosing.
    if roster.is_none_or(|roster| roster.seats.is_empty()) {
        let chosen = setup
            .player_setup
            .as_ref()
            .and_then(|setup| empires.as_ref()?.get_empire(&setup.empire))
            .map_or(shared::Culture::European, |empire| empire.culture);
        next.set(shared::PlayerId::PLAYER_1, chosen);
    }
    if *cultures != next {
        *cultures = next;
    }
}
