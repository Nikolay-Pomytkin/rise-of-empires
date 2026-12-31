//! The tutorial: a match of its own (`GameSetupData::start_tutorial`: open
//! land, a fixed seed, one peaceful rival) that walks a new player through
//! three parts: the basics of a town, an empire, and the conquest that wins
//! the match, one goal at a time ([`steps`]).
//!
//! Presentation only. Each goal is checked off from the snapshots and the
//! selection ([`Facts`], [`reached`]), never from the sim, and the steps
//! only say what to do: the player does it with the game's own controls. A
//! painted card opens the match and another ends each part, where the player
//! goes on with the same match or stops; while either is up a match the
//! client runs waits, as for the tips (`Tips::holds`). In between, the goal
//! sits in the top right corner, and the command card outlines the tile it
//! needs ([`Tutorial::focus`]). The last part ends with the match's own
//! victory screen, which waits for it (`BattleNews::hold`).
//!
//! Only graphics loss writes a rescue checkpoint. Otherwise, return to a part
//! from the main menu, in a town built for it before the match begins
//! ([`town`]).
//!
//! So that nobody waits or gets stuck ([`help`]), the later parts hand over
//! what a step costs when the player is short of it, with the developer
//! console's own `GrantResources`, and the card says so. The card also says
//! what else is in the way of a step, and a step that can no longer be done
//! is passed over.

mod cards;
mod facts;
pub(super) mod guidance;
mod help;
mod menu;
mod steps;
mod town;

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use cards::{Choice, Page};
use facts::{reached, Facts};
pub use help::Focus;
use help::{Prices, Snag};
pub(super) use menu::{choose, next_part, Pick};
use serde::{Deserialize, Serialize};
use shared::{
    BuildingType, EntityId, EntityType, GameCommand, ResourceBundle, ResourceType, UnitType,
};
use steps::{Goal, PARTS, STEPS};
pub use town::{PendingTown, TownPlugin};

use super::{main_menu::Scene, BuildIcons, PauseMenuState, UnitIcons};
use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::session::SimSession;
use crate::settings::Settings;

/// How long, in seconds, the player must be short of a step's price again
/// after a first gift before another follows.
const AGAIN: u64 = 6;
/// How long the basics, which teach waiting for what the town brings in,
/// leave a player short of something nothing is bringing in.
const BROKE: u64 = 60;
/// How long something must be in the way of a step before the card says so.
const SNAGGED: u64 = 1;
/// Soldiers further than this from home, in tiles, are called back when a
/// new part begins.
const HOME: f32 = 24.0;

/// What the victory screen says at the end of the last part.
const LAST_WORDS: &str = "Your rival's capital is yours, and the match with it. You have \
     finished the tutorial: an Easy match under Play Game is a good next step.";

/// The way from `from` to `to` (grid) on the screen, as a compass word:
/// screen east is grid (+x, -z) and screen north (+x, +z).
pub fn screen_direction(from: (f32, f32), to: (f32, f32)) -> &'static str {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let (east, north) = (dx - dz, dx + dz);
    if east == 0.0 && north == 0.0 {
        return "north";
    }
    // Eight slices of the circle, each centred on its word.
    const WORDS: [&str; 8] = [
        "east",
        "north-east",
        "north",
        "north-west",
        "west",
        "south-west",
        "south",
        "south-east",
    ];
    let turn = north.atan2(east).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
    WORDS[((turn * 8.0).round() as usize) % 8]
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Phase {
    /// Not in a tutorial match.
    #[default]
    Off,
    /// The opening card.
    Welcome,
    /// Working through a part's steps.
    Goals,
    /// The card at the end of a part, before the next.
    Finished,
    /// Done or skipped: the match goes on as any other.
    Over,
}

/// How far the player is, for the usage reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Steps got past, counting those before the part the match began with.
    pub done: usize,
    /// Steps already complete when this part was started or the town restored.
    pub skipped: usize,
    pub of: usize,
}

/// The lesson state that can't be reconstructed from the rescued town.
/// Leave textures, cached snapshots and transient hints behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Checkpoint {
    phase: Phase,
    part: usize,
    began: usize,
    step: usize,
    given: ResourceBundle,
    short_since: Option<u64>,
}

impl Checkpoint {
    pub(crate) fn valid(&self, tick: u64) -> bool {
        let Some(part) = PARTS.get(self.part) else {
            return false;
        };
        if self.began > self.part || self.short_since.is_some_and(|since| since > tick) {
            return false;
        }
        match self.phase {
            Phase::Off => false,
            Phase::Welcome => self.part == self.began && self.step == part.steps.start,
            Phase::Goals => part.steps.contains(&self.step),
            Phase::Finished => self.step == part.steps.end && self.part + 1 < PARTS.len(),
            Phase::Over => (part.steps.start..=part.steps.end).contains(&self.step),
        }
    }

    pub(crate) fn began(&self) -> usize {
        self.began
    }
}

/// Where the player is in the tutorial.
#[derive(Resource, Default)]
pub struct Tutorial {
    phase: Phase,
    /// The part being played, and the one the match began with: indices into
    /// [`PARTS`].
    part: usize,
    began: usize,
    /// The step being worked on, an index into [`STEPS`].
    step: usize,
    /// Steps before this session must not be credited again after a rescue.
    first_step: usize,
    /// The facts last looked at, and their tick.
    seen: Option<(u64, Facts)>,
    /// One 1080p painting, released as soon as its card closes.
    painting: Option<Handle<Image>>,
    /// The way to the rival's town, and to what the current step looks for,
    /// for the steps that name them.
    rival: &'static str,
    site: &'static str,
    /// What the player has been handed for this step.
    given: ResourceBundle,
    /// The tick since which they have been short of its price.
    short_since: Option<u64>,
    /// What is in the way of the step and the tick it came up, and the same
    /// once it has been for long enough for the card to say so.
    snag: Option<(Snag, u64)>,
    trouble: Option<Snag>,
    /// Parts just finished, until the settings have them.
    finished: Vec<usize>,
    /// Everything is handed over at once: a town is being built.
    generous: bool,
}

impl Tutorial {
    pub(crate) fn checkpoint(&self) -> Option<Checkpoint> {
        self.running().then_some(Checkpoint {
            phase: self.phase,
            part: self.part,
            began: self.began,
            step: self.step,
            given: self.given,
            short_since: self.short_since,
        })
    }

    pub(crate) fn resume(
        &mut self,
        saved: Checkpoint,
        session: &SimSession,
        selected: &[EntityId],
    ) {
        // A blank previous snapshot would recall the player's army as if
        // a new part had just begun, even midway through the final assault.
        let seen = Facts::of(session, selected).map(|facts| (session.tick(), facts));
        *self = Self {
            phase: saved.phase,
            part: saved.part,
            began: saved.began,
            step: saved.step,
            first_step: saved.step,
            rival: rival_direction(session),
            given: saved.given,
            short_since: saved.short_since,
            seen,
            ..Self::default()
        };
    }

    /// The tutorial as the hand that builds a town goes through it.
    fn hand() -> Self {
        Self {
            phase: Phase::Goals,
            generous: true,
            ..Self::default()
        }
    }

    /// Whether a card is up, which a match the client runs waits for.
    pub fn holds(&self) -> bool {
        matches!(self.phase, Phase::Welcome | Phase::Finished)
    }

    /// Whether the match is the tutorial, worked through or not: hints and
    /// tips keep out of its way.
    pub fn running(&self) -> bool {
        self.phase != Phase::Off
    }

    /// Whether there are steps left to do: the end of the match waits for
    /// them.
    fn teaching(&self) -> bool {
        !matches!(self.phase, Phase::Off | Phase::Over)
    }

    /// How far the player is; `None` outside the tutorial.
    pub fn progress(&self) -> Option<Progress> {
        self.running().then(|| Progress {
            done: self.step.min(STEPS.len()),
            skipped: self.first_step,
            of: STEPS.len(),
        })
    }

    fn goal(&self) -> Option<Goal> {
        (self.phase == Phase::Goals)
            .then(|| STEPS.get(self.step))
            .flatten()
            .map(|step| step.goal)
    }

    /// The command card tile the current step needs.
    pub fn focus(&self) -> Option<Focus> {
        let (_, facts) = self.seen.as_ref()?;
        help::focus(self.goal()?, facts)
    }

    /// Start with `part`, on its opening card.
    fn begin(&mut self, part: usize, session: &SimSession) {
        let part = part.min(PARTS.len() - 1);
        *self = Self {
            phase: Phase::Welcome,
            part,
            began: part,
            step: PARTS[part].steps.start,
            first_step: PARTS[part].steps.start,
            rival: rival_direction(session),
            ..Self::default()
        };
    }

    /// Go on with the part after the one just finished.
    fn next_part(&mut self) {
        self.part = (self.part + 1).min(PARTS.len() - 1);
        self.phase = Phase::Goals;
        self.seen = None;
    }

    /// Past the current step.
    fn next_step(&mut self) {
        self.step += 1;
        self.given = ResourceBundle::ZERO;
        self.short_since = None;
        self.snag = None;
        self.trouble = None;
        self.site = "";
    }

    /// Move past every step of the part `now` meets, in order; past the
    /// last, end the part.
    fn advance(&mut self, now: &Facts, before: Option<&Facts>) {
        let part = &PARTS[self.part];
        let last = self.part + 1 == PARTS.len();
        while part.steps.contains(&self.step) {
            // With the match won there is nobody left to go to war with.
            let over = last && now.won;
            if !over && !reached(STEPS[self.step].goal, now, before) {
                return;
            }
            self.next_step();
        }
        // A town being built goes straight on.
        if self.generous {
            self.part = (self.part + 1).min(PARTS.len() - 1);
            return;
        }
        self.finished.push(self.part);
        if now.won && self.part + 2 == PARTS.len() {
            // Nor any use in a last part about winning it.
            self.part += 1;
            return self.advance(now, before);
        }
        // The last part's end is the match's own.
        self.phase = if last { Phase::Over } else { Phase::Finished };
    }

    /// Take in the newest snapshot: check goals off, notice what is in the
    /// way of the one that is left, and hand over what it costs a player who
    /// can't pay.
    fn watch(&mut self, session: &mut SimSession, selected: &[EntityId]) {
        if session.current.is_none() {
            return;
        }
        let tick = session.tick();
        let before = match self.seen.take() {
            Some((seen, before)) if seen < tick => Some(before),
            Some((seen, before)) if seen == tick => {
                // The same snapshot: only the selection can have changed.
                let picked = || {
                    town::citizens(session)
                        .iter()
                        .any(|citizen| selected.contains(citizen))
                };
                if self.goal() == Some(Goal::SelectCitizens) && picked() {
                    self.next_step();
                }
                self.seen = Some((tick, before));
                return;
            }
            _ => None,
        };
        let Some(now) = Facts::of(session, selected) else {
            return;
        };
        if before.is_none() && self.part > self.began && !self.generous {
            call_home(session);
        }
        self.advance(&now, before.as_ref());
        // Looking over all of the player's land takes a while: once a second.
        if tick % u64::from(session.tick_rate.max(1)) == 0 {
            self.pass_over(session, &now);
        }
        if let Some(goal) = self.goal() {
            if self.site.is_empty() {
                self.site = site_direction(session, goal);
            }
            self.snag = match (help::snag(goal, &now), self.snag) {
                (Some(snag), Some((same, since))) if same == snag => Some((snag, since)),
                (Some(snag), _) => Some((snag, tick)),
                (None, _) => None,
            };
            let patience = SNAGGED * u64::from(session.tick_rate);
            self.trouble = self
                .snag
                .filter(|(_, since)| tick - since >= patience)
                .map(|(snag, _)| snag);
            self.supply(session, goal, &now);
        }
        self.seen = Some((tick, now));
    }

    /// Past every step that can't be done any more.
    fn pass_over(&mut self, session: &SimSession, now: &Facts) {
        while let Some(goal) = self.goal() {
            let room = |building| town::has_room(session, building);
            if !help::out_of_reach(goal, now, room) {
                return;
            }
            self.next_step();
            self.advance(now, None);
        }
    }

    /// Hand the player what they are short of for the current step.
    fn supply(&mut self, session: &mut SimSession, goal: Goal, now: &Facts) {
        let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
            return;
        };
        let Some(me) = snapshot.players.iter().find(|p| p.id == session.player) else {
            return;
        };
        let (tick, rate) = (snapshot.tick, u64::from(session.tick_rate.max(1)));
        let discount = info.modifiers(me, snapshot).research_discount();
        let price = help::price(goal, now, &Prices::of(info, me, discount));
        let mut short = help::shortfall(&price, now);
        let wait = if self.generous {
            0
        } else if self.part == 0 {
            for resource in ResourceType::ALL {
                if now.income.get(resource) > 0 {
                    short.set(resource, 0);
                }
            }
            BROKE
        } else if self.given == ResourceBundle::ZERO {
            0
        } else {
            AGAIN
        };
        if short == ResourceBundle::ZERO {
            self.short_since = None;
            return;
        }
        let since = *self.short_since.get_or_insert(tick);
        if tick - since < wait * rate {
            return;
        }
        session.enqueue(GameCommand::GrantResources { resources: short });
        self.given += short;
        self.short_since = None;
    }
}

/// The way from the player's capital to their rival's.
fn rival_direction(session: &SimSession) -> &'static str {
    let theirs = Facts::of(session, &[]).and_then(|facts| facts.rival_capital);
    match (town::capital(session), theirs) {
        (Some(mine), Some(theirs)) => screen_direction(mine, theirs.at),
        _ => "north",
    }
}

/// The way from the player's capital to what `goal` has them look for: the
/// best ground for a second city, or a rare resource.
fn site_direction(session: &SimSession, goal: Goal) -> &'static str {
    let site = match goal {
        Goal::Cities(_) => town::city_site(session).map(|(x, z)| (x as f32, z as f32)),
        Goal::Rare => town::nearest_rare(session).map(|site| site.at()),
        _ => return "",
    };
    match (town::capital(session), site) {
        (Some(from), Some(to)) => screen_direction(from, to),
        _ => "all round",
    }
}

/// Bring the player's soldiers back from the last part's battle: left there
/// they would go on fighting, and either die on the rival's land or win the
/// match before the lesson is over.
fn call_home(session: &mut SimSession) {
    let Some((x, z)) = town::capital(session) else {
        return;
    };
    let away: Vec<EntityId> = session
        .current
        .iter()
        .flat_map(|snapshot| &snapshot.entities)
        .filter(|e| e.owner == Some(session.player))
        .filter(|e| matches!(e.entity_type, EntityType::Unit(unit) if unit.is_land_military()))
        .filter(|e| shared::distance(e.position[0], e.position[2], x, z) > HOME)
        .map(|e| e.id)
        .collect();
    if !away.is_empty() {
        session.enqueue(GameCommand::Move {
            entities: away,
            target_x: x + 6.0,
            target_z: z - 6.0,
            facing: None,
        });
    }
}

/// Clear the tutorial out when the player leaves a match.
pub fn reset_tutorial(mut tutorial: ResMut<Tutorial>) {
    *tutorial = Tutorial::default();
}

/// Start the tutorial once its match has begun, and check the goals off
/// with each new snapshot. Keeps the tips' hold in step with its cards, and
/// the end of the match behind its steps.
pub fn track_tutorial(
    mut session: NonSendMut<SimSession>,
    setup: Res<GameSetupData>,
    selection: Res<SelectionState>,
    mut tutorial: ResMut<Tutorial>,
    mut tips: ResMut<super::Tips>,
    mut news: ResMut<super::BattleNews>,
    mut settings: ResMut<Settings>,
) {
    if tutorial.phase == Phase::Off {
        let begun = session.started && session.current.is_some();
        if !setup.tutorial || !begun || session.remote {
            return;
        }
        tutorial.begin(setup.tutorial_part, &session);
    }
    if tutorial.phase == Phase::Goals {
        tutorial.watch(&mut session, &selection.selected);
    }
    if tips.tutorial_holds != tutorial.holds() {
        tips.tutorial_holds = tutorial.holds();
    }
    news.hold(tutorial.teaching());
    for part in std::mem::take(&mut tutorial.finished) {
        if part + 1 == PARTS.len() {
            news.conclude(LAST_WORDS);
        }
        let key = PARTS[part].key;
        // Touching the settings writes them, so only for something new.
        if !settings.tutorial_done.iter().any(|done| done == key) {
            settings.tutorial_done.push(key.to_owned());
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn ui_tutorial(
    mut telemetry: ResMut<crate::telemetry::Telemetry>,
    mut contexts: EguiContexts,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut tutorial: ResMut<Tutorial>,
    mut next_state: ResMut<NextState<GameState>>,
    settings: Res<Settings>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    pause: Res<PauseMenuState>,
    buildings: Res<BuildIcons>,
    units: Res<UnitIcons>,
) {
    let (page, scene) = match tutorial.phase {
        Phase::Off | Phase::Over => return,
        Phase::Welcome => (Page::Welcome(tutorial.part), Scene::Rome),
        Phase::Finished => (Page::Finished(tutorial.part), Scene::Harbor),
        Phase::Goals => {
            let sheet = pause.texture(&mut contexts, &images);
            let icon = match STEPS[tutorial.step].goal {
                Goal::Placed(kind) => buildings.0.get(&kind),
                Goal::Gold => buildings.0.get(&BuildingType::Market),
                Goal::Rally => buildings.0.get(&BuildingType::Barracks),
                Goal::Rare => units.0.get(&(UnitType::Merchant, 1)),
                Goal::Research | Goal::Age(_) => buildings.0.get(&BuildingType::Library),
                Goal::Cities(_) | Goal::CapitalTaken | Goal::Victory => {
                    buildings.0.get(&BuildingType::TownCenter)
                }
                Goal::SelectCitizens | Goal::Citizens(_) => units.0.get(&(UnitType::Citizen, 1)),
                Goal::Soldiers(_) => units.0.get(&(UnitType::Infantry, 1)),
                Goal::RivalFalls => units.0.get(&(UnitType::Archer, 1)),
                Goal::Exploring => units.0.get(&(UnitType::Scout, 1)),
                Goal::Scholars(_) => units.0.get(&(UnitType::Scholar, 1)),
                Goal::TradeRoad => units.0.get(&(UnitType::Caravan, 1)),
                Goal::Army(_) | Goal::March(_) => units.0.get(&(UnitType::Cavalry, 1)),
            };
            let picture = icon
                .filter(|h| images.contains(h.id()))
                .map(|h| contexts.add_image(EguiTextureHandle::Weak(h.id())));
            let Ok(ctx) = contexts.ctx_mut() else { return };
            if cards::objective(ctx, &tutorial, &settings, sheet, picture) {
                telemetry.skip_tutorial();
                tutorial.phase = Phase::Over;
            }
            return;
        }
    };
    let sheet = pause.texture(&mut contexts, &images);
    let painting = tutorial
        .painting
        .get_or_insert_with(|| server.load(scene.path(1080)));
    let picture = images
        .contains(painting.id())
        .then(|| contexts.add_image(EguiTextureHandle::Weak(painting.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let button = page.show(ctx, scene, sheet, picture);
    let Some(choice) = button.or_else(|| page.shortcut(&keyboard)) else {
        return;
    };
    tutorial.painting = None;
    match (page, choice) {
        (Page::Finished(_), Choice::Primary) => tutorial.next_part(),
        (Page::Finished(_), Choice::Secondary) => {
            telemetry.leave(protocol::telemetry::MatchExit::PartComplete);
            next_state.set(GameState::MainMenu);
            tutorial.phase = Phase::Over;
        }
        (_, Choice::Primary) => tutorial.phase = Phase::Goals,
        (_, Choice::Secondary) => {
            // Esc also dismisses the welcome card. Only count activation
            // of the labeled Skip tutorial button as an explicit choice.
            if button.is_some() {
                telemetry.skip_tutorial();
            }
            tutorial.phase = Phase::Over;
        }
    }
}

/// Use the already loaded menu painting for the one-time invitation.
pub(super) fn offer(
    ctx: &egui::Context,
    keyboard: &ButtonInput<KeyCode>,
    sheet: Option<egui::TextureId>,
    (scene, picture): (Scene, Option<egui::TextureId>),
) -> Option<bool> {
    Page::Invitation
        .show(ctx, scene, sheet, picture)
        .or_else(|| Page::Invitation.shortcut(keyboard))
        .map(|choice| choice == Choice::Primary)
}

#[cfg(test)]
mod tests;
