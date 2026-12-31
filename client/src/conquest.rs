//! Single-player Conquest. The campaign owns the strategic position. A
//! battle borrows it through one pending expedition, never through the
//! multiplayer protocol or the skirmish save list.

mod archive;
mod atlas;
mod chart;
mod chronicle;
mod files;
mod routes;
#[cfg(test)]
mod tests;
mod usage;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass, EguiTextureHandle};
use protocol::telemetry::CampaignAction;
use shared::{AiDifficulty, EmpireId, Ruler};
use sim::conquest::{
    encounter::Encounter, Battle, Board, Campaign, Card, Outcome, Position, Starts, TurnEvent,
};
use sim::EmpireData;

use crate::ui::{crown, PauseMenuState};
use crate::{
    game_state::{random_u64, GameSetupData, GameState},
    render::ArtAssets,
    save_load::{Loaded, PendingLoad, SaveBody, SaveFrom, SaveGameEvent, SaveReport, SavedView},
    session::{SimSession, DEFAULT_TICK_RATE},
};
use archive::Run;
pub(crate) use chart::mission;

pub(crate) struct ConquestPlugin;

impl Plugin for ConquestPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Conquest>()
            .add_systems(OnEnter(GameState::Conquest), enter)
            .add_systems(OnExit(GameState::Conquest), |mut game: ResMut<Conquest>| {
                game.paintings = None;
                game.banner = None;
            })
            .add_systems(OnEnter(GameState::MainMenu), leave_battle)
            .add_systems(
                Update,
                execute.run_if(in_state(GameState::Conquest).or_else(in_state(GameState::Paused))),
            )
            .add_systems(
                EguiPrimaryContextPass,
                show.run_if(in_state(GameState::Conquest).and_then(crate::save_load::not_loading)),
            );
    }
}

#[derive(Resource, Default)]
pub(crate) struct Conquest {
    world: Option<World>,
    /// Only the featured Campaign button requests a starting selection.
    preset: Option<Ruler>,
    banner: Option<(crown::Scene, Handle<Image>)>,
    paintings: Option<[Handle<Image>; 3]>,
    error: Option<String>,
    /// A request from egui. Executed once in Update, even on a multi-pass frame.
    order: Option<Order>,
    /// Only set from the instant an expedition enters the sim until teardown.
    before_battle: Option<GameSetupData>,
    returning: bool,
    /// Once the result is known, persist it before displaying the debrief.
    resolved: Option<(Outcome, String)>,
    leaving: bool,
    dialog: Option<files::Dialog>,
}

struct World {
    board: Board,
    tree: sim::TechTree,
    atlas: atlas::Atlas,
    routes: routes::Routes,
    new_game: Draft,
    run: Option<Run>,
    selected: String,
    source: Option<String>,
    entries: Vec<archive::Entry>,
    warning: Option<String>,
    notice: Option<String>,
    journal: bool,
    destinations: bool,
    cards_open: bool,
    reserved: Option<Card>,
    playback: Option<atlas::Playback>,
    /// Drained each frame even while reports are switched off. Never saved.
    usage: Vec<(CampaignAction, u32)>,
    discovery: usage::Discovery,
    instant_turns: bool,
    recap: Option<chronicle::Reel>,
}

struct Draft {
    rulers: Vec<Ruler>,
    ruler: usize,
    difficulty: AiDifficulty,
    starts: Starts,
    seed: u64,
    preview: Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Province,
    Army,
    // The Routes drawer and the keyboard shortcut also move the camera.
    Focus,
}

#[derive(Clone, Debug, PartialEq)]
enum Order {
    Menu,
    NewCampaign,
    Review,
    Choose(usize),
    Shuffle,
    Start,
    Select(String, Pick),
    Recruit,
    Fortify,
    Improve,
    Move,
    Attack,
    Fight,
    Auto,
    End,
    Save,
    Load,
    Restore(String),
    Journal,
    Routes,
    Cards,
    Reserve(Option<Card>),
    FreeFort,
    BuyCard,
    Skip,
}

impl Run {
    fn plan(&self, battle: &Battle) -> Result<Encounter, String> {
        let mut encounter = Encounter::plan(
            &battle.expedition,
            battle.seed,
            battle.token,
            self.campaign.completed_turns,
            battle.defending,
            battle.attack_strength,
            battle.defense_strength,
            &self.ruler,
            self.difficulty,
        )?
        .with_card(battle.card)?;
        encounter.supplies = battle.supplies;
        encounter.deployment.clone_from(&battle.deployment);
        Ok(encounter)
    }

    fn pending(&self) -> Result<Encounter, String> {
        self.plan(
            self.campaign
                .pending()
                .ok_or("There is no pending battle.")?,
        )
    }

    // A checkpoint keeps the generator it started with. All other choices,
    // including the route, rulers and ages, still come from this expedition.
    fn pending_on(&self, geography: shared::Geography) -> Result<Encounter, String> {
        let mut expected = self.pending()?;
        expected.setup.geography = geography;
        Ok(expected)
    }

    fn start(&self) -> Result<Loaded, String> {
        let battle = self.pending()?;
        let runtime = battle.start(DEFAULT_TICK_RATE)?;
        Ok(Loaded {
            runtime,
            setup: battle.setup,
            seed: battle.seed,
            tick: 0,
            next_sequence: 0,
            tick_rate: DEFAULT_TICK_RATE,
            view: SavedView::default(),
        })
    }

    /// A changed battlefield can be fought from the same expedition on
    /// the board. A mismatched or corrupt checkpoint cannot.
    fn resume(&self, save: SaveBody) -> Result<Option<Loaded>, String> {
        let mut sim = save.sim;
        let expected = self.pending_on(sim.setup.geography)?;
        // Before custom rules the ages lived only on the encounter. Restore
        // them before starting the sim and constructing the HUD's MatchInfo.
        if sim.setup.geography == shared::Geography::Original
            && sim.setup.rules == shared::MatchRules::default()
        {
            if let Some(saved) = sim.encounter.as_mut().filter(|e| e.setup == sim.setup) {
                saved.setup.rules = expected.setup.rules;
                sim.setup.rules = expected.setup.rules;
            }
        }
        if sim.encounter.as_ref() != Some(&expected) {
            return Err("The battle orders and campaign do not match.".into());
        }
        let runtime = match sim::SimRuntime::restore(&sim) {
            Ok(runtime) => runtime,
            Err(sim::RestoreError::OtherWorld) => return Ok(None),
            Err(sim::RestoreError::Damaged(_)) => {
                return Err("This battle cannot be restored.".into())
            }
        };
        Ok(Some(Loaded {
            runtime,
            setup: sim.setup,
            seed: sim.seed,
            tick: sim.tick,
            next_sequence: sim.command_sequence,
            tick_rate: sim.tick_rate,
            view: save.view,
        }))
    }
}

impl World {
    fn new(data: &EmpireData, entries: Vec<archive::Entry>) -> Result<Self, String> {
        let board = Board::world(data)?;
        let rulers = crate::game_state::rulers(data);
        let first = rulers.first().ok_or("No campaign rulers are available.")?;
        let seed = random_u64();
        let starts = Starts::Historical;
        let preview = Position::new(&board, starts, seed);
        let selected = seat(&board, &preview, &first.empire);
        let new_game = Draft {
            rulers,
            ruler: 0,
            difficulty: AiDifficulty::default(),
            starts,
            seed,
            preview,
        };
        Ok(Self {
            board,
            tree: sim::GameData::embedded().tech_tree,
            new_game,
            selected,
            entries,
            run: None,
            source: None,
            atlas: default(),
            routes: default(),
            warning: None,
            notice: None,
            journal: false,
            destinations: false,
            cards_open: false,
            reserved: None,
            playback: None,
            usage: Vec::new(),
            discovery: default(),
            instant_turns: false,
            recap: None,
        })
    }

    fn ruler(&self) -> &Ruler {
        self.run
            .as_ref()
            .map_or(&self.new_game.rulers[self.new_game.ruler], |run| &run.ruler)
    }

    fn choose(&mut self, ruler: usize) {
        self.new_game.ruler = ruler;
        self.selected = seat(&self.board, &self.new_game.preview, &self.ruler().empire);
        self.atlas.focus(&self.selected);
    }

    fn refresh_routes(&mut self) {
        if let Some(run) = &self.run {
            let (age, _) = sim::conquest::battle_ages(&self.tree, run.campaign.completed_turns);
            self.routes = routes::Routes::new(&self.board, run, self.source.as_deref(), age);
        }
    }

    fn select(&mut self, id: String, pick: Pick) {
        if !self.board.provinces().contains_key(&id) {
            return;
        }
        self.notice = None;
        if let Some(run) = &self.run {
            let c = &run.campaign;
            if c.pending().is_some() {
                return;
            }
            if id != self.selected {
                self.reserved = None;
            }
            if pick != Pick::Province
                && c.position.owner(&id) == Some(&c.human)
                && c.position.has_army(&id)
            {
                self.source = Some(id.clone());
                self.refresh_routes();
            }
            if pick == Pick::Focus {
                self.atlas.focus(&id);
            }
            self.journal = false;
            self.destinations = false;
            self.selected = id;
        } else if let Some(owner) = self.new_game.preview.capital_of(&id) {
            if let Some(ruler) = self.new_game.rulers.iter().position(|r| r.empire == *owner) {
                self.choose(ruler);
            }
        }
    }

    /// Keep an army in view between turns. Only a pending battle already
    /// has an origin and destination when we return to the map.
    fn orient(&mut self) {
        let Some(run) = &self.run else { return };
        let c = &run.campaign;
        self.journal = false;
        self.destinations = false;
        self.cards_open = false;
        self.reserved = None;
        self.playback = None;
        self.recap = (c.winner().is_some() || c.defeated())
            .then(|| chronicle::Reel::new(&self.board, run, self.instant_turns));
        if let Some(battle) = c.pending() {
            self.source = Some(battle.expedition.from.clone());
            self.selected.clone_from(&battle.expedition.to);
        } else {
            let ready =
                |id: &str| c.position.has_army(id) && c.position.owner(id) == Some(&c.human);
            let at = if ready(&self.selected) {
                Some(self.selected.clone())
            } else {
                self.board.provinces().keys().find(|id| ready(id)).cloned()
            };
            self.selected = at.unwrap_or_else(|| seat(&self.board, &c.position, &c.human));
            self.source = None;
        }
        self.atlas.focus(&self.selected);
        self.refresh_routes();
    }

    fn checkpoint(&self, key: &str, name: &str) -> Result<(), String> {
        let mut run = self.run.clone().ok_or("No campaign is open.")?;
        if run.campaign.pending().is_none() {
            run.bookmark = Some(archive::Bookmark {
                province: self.selected.clone(),
                army: self.source.clone(),
                camera: self.atlas.camera(),
            });
        }
        archive::write(key, name, &run, None)
    }

    fn reopen(&mut self, mut run: Run) {
        let c = &run.campaign;
        let bookmark = run.bookmark.take().filter(|mark| {
            c.pending().is_none()
                && self.board.provinces().contains_key(&mark.province)
                && mark.army.as_deref().is_none_or(|army| {
                    c.position.has_army(army) && c.position.owner(army) == Some(&c.human)
                })
        });
        self.usage
            .push((CampaignAction::Resumed, c.completed_turns.saturating_add(1)));
        self.run = Some(run);
        self.notice = None;
        self.selected.clear();
        self.orient();
        if let Some(mark) = bookmark {
            self.selected = mark.province;
            self.source = mark.army;
            self.refresh_routes();
            self.atlas.restore_camera(mark.camera);
        }
    }

    fn remember(&mut self) {
        if self.run.is_some() {
            self.warning = self
                .checkpoint("continue", "Continue")
                .err()
                .map(|e| format!("Campaign not saved. {e}"));
        }
    }

    /// Save the committed expedition before entering the battlefield. If the
    /// checkpoint fails, show the warning on the map and leave Fight available.
    fn launch_attack(&mut self) -> Result<Option<Loaded>, String> {
        self.play(Order::Attack)?;
        self.remember();
        if self.warning.is_some() {
            return Ok(None);
        }
        let run = self.run.as_ref().ok_or("No campaign is open.")?;
        // Claims and overruns resolve on the board.
        run.campaign.pending().map(|_| run.start()).transpose()
    }

    fn launch_pending(&mut self) -> Result<Option<Loaded>, String> {
        if let Some(card) = self.reserved {
            let run = self.run.as_mut().ok_or("No campaign is open.")?;
            run.campaign.defend_with(&self.board, card)?;
            let turn = run.campaign.completed_turns.saturating_add(1);
            self.discovery.committed(&mut self.usage, turn);
            self.usage.push((CampaignAction::CardPlayed, turn));
            self.reserved = None;
            self.refresh_routes();
            self.remember();
            if self.warning.is_some() {
                return Ok(None);
            }
        }
        self.run
            .as_ref()
            .ok_or("No campaign is open.")?
            .start()
            .map(Some)
    }

    fn show_events(&mut self, events: Vec<TurnEvent>, turn: u32, first: Option<chronicle::Method>) {
        if let Some(run) = &mut self.run {
            run.record(&self.board, &events, turn, first);
        }
        let camera = self.atlas.camera();
        self.orient();
        if self.recap.is_none() && !self.instant_turns && !events.is_empty() {
            let (age, _) = sim::conquest::battle_ages(&self.tree, turn);
            self.playback = Some(atlas::Playback::new(
                &self.board,
                events,
                camera,
                turn,
                age.era,
                &self.run.as_ref().unwrap().campaign.human,
            ));
        }
    }

    /// Only mutate on a strategic order. Looking at a position, previewing
    /// a battle or reading an old save must not replace Continue.
    fn play(&mut self, order: Order) -> Result<(), String> {
        self.notice = None;
        let mut events = Vec::new();
        let mut turn = 0;
        let d = &mut self.new_game;
        if order == Order::Start {
            let ruler = d.rulers[d.ruler].clone();
            self.run = Some(Run {
                campaign: Campaign::new(&self.board, ruler.empire.clone(), d.starts, d.seed)?,
                ruler,
                difficulty: d.difficulty,
                chronicle: Some(default()),
                bookmark: None,
            });
        } else {
            let c = &mut self.run.as_mut().ok_or("No campaign is open.")?.campaign;
            turn = c.completed_turns;
            let from = || self.source.as_deref().ok_or("Select an army first.");
            match order {
                Order::Recruit => c.recruit(&self.board, &self.selected)?,
                Order::Fortify => c.fortify(&self.board, &self.selected)?,
                Order::Improve => c.improve(&self.board, &self.selected)?,
                Order::BuyCard => c.buy_card()?,
                Order::FreeFort => {
                    c.free_fort(&self.board, &self.selected)?;
                    self.cards_open = false;
                }
                Order::Move => events.push(c.move_army(&self.board, from()?, &self.selected)?),
                Order::Attack => {
                    events = c.attack_with(&self.board, from()?, &self.selected, self.reserved)?
                }
                Order::End => events = c.end_turn(&self.board)?,
                Order::Auto => {
                    let target = c
                        .pending()
                        .ok_or("No defense is pending.")?
                        .expedition
                        .to
                        .clone();
                    events = c.auto_defend(&self.board)?;
                    let held = c.position.owner(&target) == Some(&c.human);
                    let name = &self.board.provinces()[&target].name;
                    self.notice = Some(if held {
                        format!("Your army held {name}.")
                    } else {
                        format!("Your empire lost {name}.")
                    });
                }
                _ => return Err("Unknown order.".to_owned()),
            }
        }
        self.record_order(&order, &events, turn);
        if matches!(
            order,
            Order::Fortify | Order::Improve | Order::FreeFort | Order::BuyCard
        ) {
            self.refresh_routes();
        } else {
            if let Some(card) = events.first().and_then(|e| e.earned) {
                self.notice = Some(format!("Earned {}. Open Cards to use it.", card.label()));
            }
            if let Some(wonder) = events
                .first()
                .filter(|e| order == Order::Attack && e.action == sim::conquest::Action::Captured)
                .and_then(|e| self.board.provinces()[&e.to].wonder)
            {
                let text = format!(
                    "{}   {} at the start of each battle.",
                    wonder.name(),
                    wonder.bonus()
                );
                self.notice = Some(match self.notice.take() {
                    Some(card) => format!("{card}   {text}"),
                    None => text,
                });
            }
            let auto = (order == Order::Auto).then_some(chronicle::Method::Automatic);
            self.show_events(events, turn, auto);
        }
        Ok(())
    }

    fn resolve(&mut self, session: &SimSession) -> Result<(Outcome, String), String> {
        let run = self.run.as_mut().ok_or("No campaign is open.")?;
        let encounter = session
            .runtime
            .as_ref()
            .and_then(|r| r.encounter())
            .ok_or("Missing battle orders.")?;
        if session.remote
            || session.watching()
            || session.seed != encounter.seed
            || &run.pending_on(encounter.setup.geography)? != encounter
        {
            return Err("This result belongs to a different campaign battle.".into());
        }
        // The score card only announces an ending. Take the result from
        // the matching simulation, including a defeat on the first tick.
        let status = session
            .current
            .as_ref()
            .and_then(|s| {
                s.players
                    .iter()
                    .find(|p| p.id == shared::PlayerId::PLAYER_1)
            })
            .map(|p| p.status);
        let outcome = match status {
            Some(shared::PlayerStatus::Won) => Outcome::Victory,
            Some(shared::PlayerStatus::Defeated) => Outcome::Defeat,
            Some(shared::PlayerStatus::Draw) => Outcome::Draw,
            _ => return Err("The battle is still in progress.".into()),
        };
        let pending = run.campaign.pending().ok_or("No battle is pending.")?;
        let defending = pending.defending;
        let target = &self.board.provinces()[&pending.expedition.to].name;
        let effect = match (pending.defending, outcome) {
            (_, Outcome::Draw) => {
                format!("Neither side took ground at {target}. Both armies remain in place.")
            }
            (true, Outcome::Victory) => format!("Your army held {target}."),
            (true, Outcome::Defeat) => format!("Your empire lost {target}."),
            (false, Outcome::Victory) => format!("You took {target}."),
            (false, Outcome::Defeat) => format!("Your expedition to {target} failed."),
        };
        let c = &mut run.campaign;
        let turn = c.completed_turns;
        let wonders = c.wonders(&self.board, &c.human);
        let supplies = c.supplies(&self.board, &c.human);
        let income = c.income(&c.human);
        let limit = c.army_limit(&c.human);
        let events = c.resolve(&self.board, encounter.token, outcome)?;
        self.usage.push((
            if defending {
                CampaignAction::Defense
            } else {
                CampaignAction::Attack
            },
            turn.saturating_add(1),
        ));
        usage::record_changes(
            &mut self.usage,
            c,
            &self.board,
            &events,
            turn.saturating_add(1),
        );
        let mut lines = vec![effect];
        if let Some(card) = events[0].earned {
            lines.push(format!("Earned {}. {}", card.label(), card.description()));
        }
        if !c.defeated() {
            let held = c.wonders(&self.board, &c.human);
            for w in held.iter().filter(|w| !wonders.contains(w)) {
                lines.push(format!(
                    "{}   {} at the start of each battle.",
                    w.name(),
                    w.bonus()
                ));
            }
            for w in wonders.iter().filter(|w| !held.contains(w)) {
                lines.push(format!("Lost {}.", w.name()));
            }
            let after = c.supplies(&self.board, &c.human);
            let changes = shared::ResourceType::ALL
                .into_iter()
                .filter_map(|kind| {
                    let diff = i64::from(after.get(kind)) - i64::from(supplies.get(kind));
                    (diff != 0).then(|| format!("{diff:+} {}", kind.word()))
                })
                .collect::<Vec<_>>();
            if !changes.is_empty() {
                lines.push(format!(
                    "Battle income per minute   {}",
                    changes.join(" · ")
                ));
            }
            if income != c.income(&c.human) {
                lines.push(format!(
                    "Tribute per turn   {income} → {}",
                    c.income(&c.human)
                ));
            }
            if limit != c.army_limit(&c.human) {
                lines.push(format!("Army limit   {limit} → {}", c.army_limit(&c.human)));
            }
        }
        let seconds = session.tick() / u64::from(session.tick_rate.max(1));
        self.show_events(events, turn, Some(chronicle::Method::Fought(seconds)));
        Ok((outcome, lines.join("\n")))
    }
}

/// Per-province infrastructure, before armies or the empire's wonders.
fn garrison(level: u8, age: u8) -> String {
    std::iter::once("City")
        .chain(sim::conquest::defenses(level, age).map(|kind| kind.noun()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn seat(board: &Board, position: &Position, empire: &EmpireId) -> String {
    board
        .provinces()
        .keys()
        .find(|id| position.capital_of(id) == Some(empire))
        .cloned()
        .unwrap_or_default()
}

fn enter(mut game: ResMut<Conquest>, data: Res<EmpireData>, mut report: ResMut<SaveReport>) {
    report.loading = false;
    game.returning = false;
    if game.world.is_none() {
        if let Err(reason) = game.open_setup(&data, archive::list()) {
            game.error = Some(reason);
        }
    }
}

fn leave_battle(
    mut game: ResMut<Conquest>,
    mut setup: ResMut<GameSetupData>,
    pending: NonSend<PendingLoad>,
    mut next: ResMut<NextState<GameState>>,
    mut report: ResMut<SaveReport>,
) {
    // Loading a different checkpoint from Pause also goes through MainMenu.
    if pending.0.is_some() {
        return;
    }
    if let Some(previous) = game.before_battle.take() {
        *setup = previous;
    }
    if game.returning {
        game.resolved = None;
        report.loading = true;
        next.set(GameState::Conquest);
    } else {
        *game = default();
    }
}

fn execute(
    mut game: ResMut<Conquest>,
    data: Res<EmpireData>,
    mut setup: ResMut<GameSetupData>,
    mut next: ResMut<NextState<GameState>>,
    mut pending: NonSendMut<PendingLoad>,
    mut report: ResMut<SaveReport>,
) {
    let Some(order) = game.order.take() else {
        return;
    };
    let apply = || -> Result<(), String> {
        game.error = None;
        let in_battle = game.in_battle();
        let Some(world) = game.world.as_mut() else {
            next.set(GameState::MainMenu);
            return Ok(());
        };
        let loaded = match order {
            Order::Menu => {
                next.set(GameState::MainMenu);
                return Ok(());
            }
            Order::NewCampaign => {
                *world = World::new(&data, archive::list())?;
                return Ok(());
            }
            Order::Review => {
                if let Some(recap) = &mut world.recap {
                    recap.playing = false;
                    recap.map_open = !recap.map_open;
                    world.journal = false;
                    world.cards_open = false;
                }
                return Ok(());
            }
            Order::Save | Order::Load => {
                game.open_archive(order == Order::Save);
                return Ok(());
            }
            Order::Choose(i) => {
                world.choose(i);
                return Ok(());
            }
            Order::Shuffle => {
                let d = &mut world.new_game;
                d.seed = random_u64();
                d.preview = Position::new(&world.board, d.starts, d.seed);
                let i = d.ruler;
                world.choose(i);
                return Ok(());
            }
            Order::Select(id, pick) => {
                world.select(id, pick);
                return Ok(());
            }
            Order::Skip => {
                world.playback = None;
                return Ok(());
            }
            Order::Cards => {
                world.cards_open = !world.cards_open;
                return Ok(());
            }
            Order::Reserve(card) => {
                world.reserved = card;
                world.cards_open = false;
                return Ok(());
            }
            Order::Routes => {
                world.destinations = !world.destinations;
                world.journal = false;
                return Ok(());
            }
            Order::Journal => {
                world.destinations = false;
                world.journal = !world.journal;
                return Ok(());
            }
            Order::Restore(key) => {
                let (run, body) = archive::load(&key, &world.board)?;
                let checkpoint = body.is_some();
                let loaded = body.map(|save| run.resume(save)).transpose()?.flatten();
                world.reopen(run);
                world.warning = (checkpoint && loaded.is_none()).then(|| "The battlefield changed. Your campaign is intact. Choose Fight battle to restart this encounter. Your save is unchanged.".to_owned());
                game.dialog = None;
                if in_battle && loaded.is_none() {
                    game.returning = true;
                    report.loading = true;
                    next.set(GameState::MainMenu);
                }
                loaded
            }
            Order::Attack => world.launch_attack()?,
            Order::Fight => world.launch_pending()?,
            order => {
                world.play(order)?;
                world.remember();
                None
            }
        };
        if let Some(loaded) = loaded {
            // A load from Pause can replace the session without first
            // tearing down the campaign. Debriefs belong to one battle.
            game.resolved = None;
            game.before_battle.get_or_insert_with(|| setup.clone());
            setup.lead(loaded.setup.rulers.first().and_then(Option::as_ref));
            pending.0 = Some(loaded);
            report.loading = true;
            next.set(if in_battle {
                GameState::MainMenu
            } else {
                GameState::InGame
            });
        }
        Ok(())
    };
    if let Err(reason) = apply() {
        game.error = Some(reason);
    }
}

#[allow(clippy::too_many_arguments)]
fn show(
    mut contexts: EguiContexts,
    mut gallery: ResMut<crown::Gallery>,
    sheet: Res<PauseMenuState>,
    mut game: ResMut<Conquest>,
    data: Res<EmpireData>,
    art: Option<Res<ArtAssets>>,
    images: Res<Assets<Image>>,
    server: Res<AssetServer>,
) {
    // The small atlas can be used during the full relief's download and
    // decode. Both follow the same projected coastlines at every zoom.
    let [overview, pieces, relief] = game
        .paintings
        .get_or_insert_with(|| {
            [
                server.load("conquest/overview.webp"),
                server.load("conquest/pieces.webp"),
                server.load("conquest/relief.webp"),
            ]
        })
        .each_ref()
        .map(|handle| {
            images
                .contains(handle.id())
                .then(|| contexts.add_image(EguiTextureHandle::Weak(handle.id())))
        });
    if let Some(world) = game.world.as_mut() {
        world.atlas.relief = relief.or(overview);
        world.atlas.pieces = pieces;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let ctx = ctx.clone();
    let game = &mut *game;
    let mut menu = crown::Art::default();
    menu.frame = sheet.texture(&mut contexts, &images);
    if let Some(world) = &game.world {
        let empire = &data.empires[&world.ruler().empire];
        if world.run.is_none() {
            menu.load_empire(
                empire,
                &mut game.banner,
                &server,
                &images,
                &mut contexts,
                art.as_deref(),
            );
        } else {
            game.banner = None;
            menu.load_portraits(empire, &images, &mut contexts, art.as_deref());
        }
        if world.run.is_none() || world.recap.as_ref().is_some_and(|r| !r.map_open) {
            gallery.paint(&ctx, &mut contexts, &server, &images, 0.);
        }
    }
    let modal = game.dialog.is_some();
    let request = chart::show(
        &ctx,
        game.world.as_mut(),
        &data,
        &menu,
        game.error.as_deref(),
        modal,
    );
    if modal {
        game.files(&ctx, None, menu.frame);
    } else if game.order.is_none() {
        game.order = request;
    }
}

impl Conquest {
    pub(crate) fn preset(&mut self, ruler: &Ruler) {
        self.preset = Some(ruler.clone());
    }

    fn open_setup(
        &mut self,
        data: &EmpireData,
        entries: Vec<archive::Entry>,
    ) -> Result<(), String> {
        let mut world = World::new(data, entries)?;
        if let Some(ruler) = self.preset.take() {
            if let Some(index) = world.new_game.rulers.iter().position(|r| *r == ruler) {
                world.choose(index);
            }
        }
        self.world = Some(world);
        Ok(())
    }

    pub(crate) fn in_battle(&self) -> bool {
        self.before_battle.is_some()
    }
    pub(crate) fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }
    pub(crate) fn leaving(&mut self) -> bool {
        std::mem::take(&mut self.leaving)
    }
    pub(crate) fn save_and_leave(&mut self) {
        self.leaving = true;
    }

    pub(crate) fn show_result(
        &mut self,
        ctx: &egui::Context,
        session: &SimSession,
        next: &mut NextState<GameState>,
        sheet: Option<egui::TextureId>,
    ) {
        if self.returning {
            return;
        }
        // Escape may have queued Pause just before the last simulation
        // tick. Once the battle has ended only the debrief should open.
        if matches!(
            next,
            NextState::Pending(GameState::Paused)
                | NextState::PendingIfDifferent(GameState::Paused)
        ) {
            next.reset();
        }
        let Some(world) = self.world.as_mut() else {
            return;
        };
        if self.resolved.is_none() && self.error.is_none() {
            match world.resolve(session) {
                Ok(result) => {
                    self.resolved = Some(result);
                    world.remember();
                }
                Err(reason) => self.error = Some(reason),
            }
        }
        if chart::result(
            ctx,
            self.resolved.as_ref(),
            world.recap.is_some(),
            sheet,
            self.error.as_deref().or(world.warning.as_deref()),
        ) {
            self.returning = true;
            next.set(GameState::MainMenu);
        }
    }
}
