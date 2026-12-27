//! Aircraft over a real match, for reviewing all that a player sees of them.
//!
//!   `cargo run -p client -- --dev-capture air_card+aim+raid out.png 1440x757`
//!
//! Seven computer opponents build their towns for ROE_CAPTURE_TICK ticks
//! (default 8 minutes), on a map ([`SEED`], or ROE_CAPTURE_SEED) where the
//! viewer's nearest neighbour is in reach of a Biplane. They play on after
//! that, with a player's orders for those two besides, since they know
//! nothing of aircraft: they are given the age and the stores for it, their
//! citizens build airfields and guns, and their squadrons are trained and
//! sent. Each subject ([`Stage::play`]) is photographed at the moment it is
//! about, after a second of play, so what moves is seen moving.
//!
//! ROE_POINTER, ROE_CLICKS, ROE_HUD, ROE_UI and ROE_PANELS do what they do
//! for a `hud_` scene, and `card@340,610` rests the pointer on that point for
//! that picture alone (`builders@569,555;340,640` clicks the first of the two
//! before it). ROE_CAPTURE_SEQUENCE=1 saves every frame, 20 to a second, of
//! the seconds before the moment and after it.

use std::cell::RefCell;
use std::collections::VecDeque;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{
    AgeId, AirPhase, AirState, BuildingType, CitizenActivity, EntityId, EntitySnapshot, EntityType,
    GameCommand, MapKind, PlayerId, ResourceBundle, ResourceType, SkirmishSetup, TechId, UnitType,
    WorldSnapshot, MAX_AI_OPPONENTS,
};
use sim::SimRuntime;

use super::hud::VIEWER;
use crate::input::{Armed, InputState};
use crate::iso::grid_to_screen;
use crate::session::{MatchInfo, SimSession};

/// The match they are played in. In most, no two capitals are this near, or
/// one of the two is taken too soon. If the opponents learn to fight better,
/// another may be needed: try some with ROE_CAPTURE_SEED.
const SEED: u64 = 9_001_524;
const MAP: MapKind = MapKind::EastWest;
/// Minutes of play before the first order.
const MINUTES: u64 = 8;
/// What the two players are kept in, of everything but knowledge: enough for
/// all they are told to do. Without knowledge their computers can't take them
/// on to the next age.
const STORES: u32 = 1_600;
/// Snapshots shown before a picture is taken, a second of play, and before
/// one of what comes down out of the sky. And the frames each is on screen
/// for.
const LEAD: u32 = 20;
const LONG_LEAD: u32 = 76;
const FRAMES_A_TICK: u32 = 3;
/// Snapshots in a sequence, a frame each, and how many of them come after the
/// moment its picture would be taken.
const SEQUENCE: u32 = 170;
const AFTER: u32 = 125;

/// How far Biplanes fly, in tiles.
fn reach() -> f32 {
    let data = sim::GameData::embedded();
    let biplane = data.unit_defs.for_type(UnitType::Squadron);
    let flight = biplane.and_then(|def| def.flight);
    flight.expect("a squadron flies").reach
}

/// Whether `scene` is one of these.
pub(crate) fn is_air(scene: &str) -> bool {
    scene.starts_with("air_")
}

/// The match they are played in: everyone in it, and nobody has to drill for
/// oil first. And its seed.
pub(crate) fn set_up(setup: &mut SkirmishSetup) -> u64 {
    setup.ai_opponents = MAX_AI_OPPONENTS;
    setup.map = MAP;
    setup.requirements = false;
    setup.goals = false;
    let seed = std::env::var("ROE_CAPTURE_SEED").ok();
    seed.and_then(|seed| seed.parse().ok()).unwrap_or(SEED)
}

/// Frames from the start of a shot to its picture.
pub(super) fn frames(sequence: bool) -> u32 {
    if sequence {
        return SEQUENCE;
    }
    let lead = SHOT.with(|shot| shot.borrow().as_ref().map(|shot| shot.lead));
    lead.unwrap_or(LEAD) * FRAMES_A_TICK
}

/// One picture: the play up to it, and what the player is doing.
struct Shot {
    film: VecDeque<WorldSnapshot>,
    /// How many snapshots that is.
    lead: u32,
    selected: Vec<EntityId>,
    focus: Vec2,
    zoom: f32,
    /// An order waiting for its click, and where the pointer is.
    armed: Option<(Armed, Vec2)>,
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
    static SHOT: RefCell<Option<Shot>> = const { RefCell::new(None) };
}

/// Play the towns up, and keep the match for the shots.
pub(crate) fn open(mut runtime: SimRuntime, info: MatchInfo) -> WorldSnapshot {
    let rate = u64::from(runtime.tick_rate());
    let ticks = std::env::var("ROE_CAPTURE_TICK")
        .ok()
        .and_then(|tick| tick.parse().ok())
        .unwrap_or(MINUTES * 60 * rate);
    for _ in 0..ticks {
        runtime.step();
    }
    let look = SimSession {
        info: Some(info),
        player: VIEWER,
        tick_rate: runtime.tick_rate(),
        ..SimSession::default()
    };
    let mut stage = Stage {
        runtime,
        look,
        rival: VIEWER,
        film: VecDeque::new(),
        keep: LEAD as usize,
        bases: [EntityId(0); 2],
        mark: EntityId(0),
        guns: Vec::new(),
    };
    stage.prepare();
    let world = stage.world().clone();
    STAGE.with(|held| *held.borrow_mut() = Some(stage));
    world
}

/// Play on to what `subject` is about, and hold it ready to be shown.
/// Where the camera goes, and how far out.
pub(super) fn stage(subject: &str, sequence: bool) -> (Vec2, f32) {
    STAGE.with(|stage| {
        let mut stage = stage.borrow_mut();
        let stage = stage.as_mut().expect("an air scene is open");
        stage.keep = if sequence { SEQUENCE } else { LEAD } as usize;
        let shot = stage.play(subject);
        // Both axes point up the screen, so this lifts the subject above
        // the panels.
        let framing = (shot.focus - Vec2::splat(1.5 * shot.zoom), shot.zoom);
        SHOT.with(|held| *held.borrow_mut() = Some(shot));
        framing
    })
}

/// What the held shot has selected.
pub(super) fn selected() -> Vec<EntityId> {
    SHOT.with(|shot| {
        let shot = shot.borrow();
        shot.as_ref().map_or_else(Vec::new, |s| s.selected.clone())
    })
}

/// Show the held shot as it is `frame` frames in.
pub(super) fn advance(frame: u32, sequence: bool, session: &mut SimSession) {
    let each = if sequence { 1 } else { FRAMES_A_TICK };
    SHOT.with(|shot| {
        let mut shot = shot.borrow_mut();
        let Some(shot) = shot.as_mut() else { return };
        if frame.is_multiple_of(each) {
            if let Some(next) = shot.film.pop_front() {
                session.show(next, frame == 0);
            }
        }
        session.alpha = (frame % each + 1) as f32 / each as f32;
    });
}

/// Keep the shot's order armed and the pointer where it is wanted: there is
/// no window for a mouse to be in. (The shot is the main thread's, and so is
/// the session.)
pub(super) fn hold_the_order(
    _session: NonSend<SimSession>,
    mut input: ResMut<InputState>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
) {
    let armed = SHOT.with(|shot| shot.borrow().as_ref().and_then(|shot| shot.armed));
    let Some((armed, at)) = armed else {
        input.armed = None;
        return;
    };
    let world = grid_to_screen(at.x, at.y);
    input.armed = Some(armed);
    input.mouse_grid = Some(at);
    input.mouse_world = Some(world);
    if let Ok((camera, transform)) = camera.single() {
        input.mouse_screen = camera.world_to_viewport(transform, world.extend(0.0)).ok();
    }
}

/// A match in play, and what the shots are about.
struct Stage {
    runtime: SimRuntime,
    /// The client's eye on it, for where buildings may go.
    look: SimSession,
    /// Whom the viewer fights: their nearest neighbour.
    rival: PlayerId,
    /// The last snapshots, for the shot being made.
    film: VecDeque<WorldSnapshot>,
    keep: usize,
    /// The viewer's airfield and the rival's.
    bases: [EntityId; 2],
    /// The rival's building the viewer raids, and the guns beside it.
    mark: EntityId,
    guns: Vec<EntityId>,
}

fn at(entity: &EntitySnapshot) -> Vec2 {
    Vec2::new(entity.position[0], entity.position[2])
}

impl Stage {
    fn world(&self) -> &WorldSnapshot {
        self.runtime.get_snapshot().expect("a snapshot")
    }

    fn find(&self, id: EntityId) -> Option<&EntitySnapshot> {
        self.world().entities.iter().find(|e| e.id == id)
    }

    fn place(&self, id: EntityId) -> Vec2 {
        self.find(id).map_or(Vec2::ZERO, at)
    }

    fn order(&mut self, player: PlayerId, orders: Vec<GameCommand>) {
        self.runtime.enqueue_for_next_tick(player, 0, orders);
    }

    /// Play on, a snapshot every `every` ticks, until `done` or `seconds`
    /// have passed. Whether it was done.
    fn until(
        &mut self,
        seconds: u32,
        every: u32,
        mut done: impl FnMut(&WorldSnapshot) -> bool,
    ) -> bool {
        for tick in 1..=seconds * self.runtime.tick_rate() {
            self.runtime.step();
            if tick % every != 0 {
                continue;
            }
            self.runtime.capture_snapshot();
            if every == 1 {
                self.film.push_back(self.world().clone());
                while self.film.len() > self.keep {
                    self.film.pop_front();
                }
            }
            if done(self.runtime.get_snapshot().expect("a snapshot")) {
                return true;
            }
        }
        false
    }

    fn wait(&mut self, seconds: u32) {
        self.until(seconds, 20, |_| false);
    }

    fn own(&self, player: PlayerId, kind: EntityType) -> Vec<&EntitySnapshot> {
        let all = self.world().entities.iter();
        all.filter(|e| e.owner == Some(player) && e.entity_type == kind)
            .collect()
    }

    /// Have `player`'s citizens build `kind` as near `near` as it may go.
    fn build(&mut self, player: PlayerId, kind: BuildingType, near: Vec2) -> EntityId {
        let world = self.world().clone();
        self.look.show(world, true);
        let mut steps: Vec<IVec2> = (-60..=60)
            .flat_map(|z| (-60..=60).map(move |x| IVec2::new(x, z)))
            .collect();
        steps.sort_by_key(|step| (step.length_squared(), step.x, step.y));
        let from = IVec2::new(
            shared::nearest_grid_step(near.x),
            shared::nearest_grid_step(near.y),
        );
        let problem =
            |step: IVec2| crate::render::placement_problem(&self.look, player, kind, step, None);
        let step = steps
            .into_iter()
            .map(|step| step + from)
            .find(|&step| problem(step).is_none())
            .unwrap_or_else(|| panic!("no room for a {kind:?}: {:?}", problem(from)));
        let mut builders = self.own(player, EntityType::Unit(UnitType::Citizen));
        let site = step.as_vec2() / shared::GRID_STEPS as f32;
        builders.sort_by(|a, b| at(a).distance(site).total_cmp(&at(b).distance(site)));
        let builders = builders.into_iter().take(10).map(|e| e.id).collect();
        self.order(
            player,
            vec![GameCommand::Build {
                builders,
                building_type: kind,
                grid_x: step.x,
                grid_z: step.y,
            }],
        );
        let what = |e: &&EntitySnapshot| {
            e.owner == Some(player)
                && e.entity_type == EntityType::Building(kind)
                && at(e).distance(site) < 0.6
        };
        let done = self.until(180, 10, |world| {
            let mut all = world.entities.iter();
            all.find(what).is_some_and(|e| e.construction.is_none())
        });
        assert!(done, "a {kind:?} was not finished");
        let id = self.world().entities.iter().find(what).expect("built").id;
        id
    }

    fn sides(&self) -> [PlayerId; 2] {
        [VIEWER, self.rival]
    }

    /// Everything a player may need, whatever their computer spends it on.
    fn supply(&mut self) {
        for player in self.sides() {
            let all = &self.world().players;
            let have = all.iter().find(|p| p.id == player).expect("the player");
            let mut resources = ResourceBundle::ZERO;
            for resource in ResourceType::ALL {
                if resource != ResourceType::Knowledge {
                    let short = STORES.saturating_sub(have.resources.get(resource));
                    resources.set(resource, short);
                }
            }
            self.order(player, vec![GameCommand::GrantResources { resources }]);
        }
    }

    /// Room for `player` to train a squadron, soldiers going before citizens.
    fn make_room(&mut self, player: PlayerId) {
        let mut players = self.world().players.iter();
        let full = players.any(|p| p.id == player && p.population + 3 > p.population_cap);
        if !full {
            return;
        }
        let all = self.world().entities.iter();
        let people = all.filter(|e| e.owner == Some(player) && e.inside.is_none());
        let some = |soldiers: bool| {
            people.clone().filter(move |e| match e.entity_type {
                EntityType::Unit(UnitType::Citizen) => !soldiers,
                EntityType::Unit(unit) => soldiers && unit.is_military(),
                EntityType::Building(_) | EntityType::ResourceNode(_) => false,
            })
        };
        let entities = some(true).chain(some(false)).take(6).map(|e| e.id);
        let entities = entities.collect();
        self.order(player, vec![GameCommand::Delete { entities }]);
    }

    /// What may keep `player` from doing as they are told.
    fn state_of(&self, player: PlayerId) -> impl std::fmt::Debug {
        let mut players = self.world().players.iter();
        let player = players.find(|p| p.id == player);
        player.map(|p| (p.status, p.population, p.population_cap, p.resources))
    }

    fn squadrons(&self, base: EntityId) -> Vec<(EntityId, AirState)> {
        let all = self.world().entities.iter();
        all.filter_map(|e| Some((e.id, e.air.filter(|air| air.base == Some(base))?)))
            .collect()
    }

    fn train(&mut self, side: usize, count: usize) {
        let (player, base) = (self.sides()[side], self.bases[side]);
        let have = self.squadrons(base).len();
        for _ in have..count {
            // Their computer may have spent it all, or filled the town, by
            // the time the order is given.
            let trained = (0..4).any(|_| {
                self.supply();
                self.make_room(player);
                self.wait(1);
                self.order(
                    player,
                    vec![GameCommand::QueueUnit {
                        building: base,
                        unit_type: UnitType::Squadron,
                    }],
                );
                let before = self.squadrons(base).len();
                let home = |world: &WorldSnapshot| {
                    let all = world.entities.iter();
                    all.filter(|e| e.air.is_some_and(|air| air.base == Some(base)))
                        .count()
                        > before
                };
                self.until(40, 10, home)
            });
            assert!(
                trained,
                "no squadron was trained: {:?}",
                self.state_of(player)
            );
        }
    }

    /// Both sides' airfields, and guns round what the viewer will raid.
    fn prepare(&mut self) {
        self.wait(1);
        let town = |stage: &Self, player| {
            let towns = stage.own(player, EntityType::Building(BuildingType::TownCenter));
            towns.first().map(|town| at(town))
        };
        let here = town(self, VIEWER).expect("a town");
        let (rival, there) = (3..=MAX_AI_OPPONENTS + 1)
            .map(PlayerId)
            .filter_map(|player| Some((player, town(self, player)?)))
            .min_by(|(_, a), (_, b)| a.distance(here).total_cmp(&b.distance(here)))
            .expect("a neighbour");
        self.rival = rival;
        let homes = [here, there];
        info!(
            "Air scene: towns at {homes:?}, {:.0} tiles apart",
            here.distance(there)
        );
        let age = AgeId::new("industrial_age");
        for player in self.sides() {
            self.order(player, vec![GameCommand::ReachAge { age: age.clone() }]);
        }
        self.wait(1);
        self.supply();
        self.wait(1);
        for (side, player) in self.sides().into_iter().enumerate() {
            // On the side of the town that faces the other.
            let toward = (homes[1 - side] - homes[side]).normalize_or(Vec2::X);
            self.bases[side] =
                self.build(player, BuildingType::Airfield, homes[side] + toward * 9.);
        }
        // What stands nearest the viewer of the rival's, and is worth it.
        let base = self.place(self.bases[0]);
        let mut marks: Vec<(f32, EntityId, Vec2)> = self
            .world()
            .entities
            .iter()
            .filter(|e| e.owner == Some(rival) && e.id != self.bases[1])
            .filter(|e| match e.entity_type {
                EntityType::Building(kind) => {
                    !kind.is_wall()
                        && kind != BuildingType::TownCenter
                        && kind != BuildingType::Farm
                }
                _ => false,
            })
            .filter(|e| e.construction.is_none())
            .map(|e| (at(e).distance(base), e.id, at(e)))
            .collect();
        marks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (away, mark, place) = marks[0];
        info!("Air scene: raiding {mark:?} at {place}, {away:.0} tiles from the airfield");
        assert!(away < reach(), "out of a Biplane's reach");
        self.mark = mark;
    }

    /// Guns for both sides, the rival's round what the viewer raids. Nobody
    /// may bomb what they have never seen, so before there are any, a
    /// squadron goes to look.
    fn defend(&mut self) {
        if !self.guns.is_empty() {
            return;
        }
        let place = self.place(self.mark);
        self.look_at(0, place);
        for (player, near) in [
            (self.rival, place),
            (self.rival, place),
            (VIEWER, self.place(self.bases[0])),
        ] {
            self.supply();
            self.wait(1);
            let gun = self.build(player, BuildingType::AntiAirGun, near);
            self.guns.push(gun);
        }
    }

    /// Three Destroyers of the viewer's, off the coast by their airfield.
    fn fleet(&mut self) {
        let age = AgeId::new("modern_age");
        self.order(VIEWER, vec![GameCommand::ReachAge { age }]);
        let home = self.place(self.bases[0]);
        self.wait(1);
        self.supply();
        let yard = self.build(VIEWER, BuildingType::Dockyard, home);
        for tier in 2..=4 {
            self.supply();
            let mut resources = ResourceBundle::ZERO;
            resources.knowledge = 400;
            let id = format!("galley_{tier}");
            let research = GameCommand::ResearchTech {
                building: yard,
                tech_id: TechId::new(id.clone()),
            };
            self.order(VIEWER, vec![GameCommand::GrantResources { resources }]);
            self.wait(1);
            self.order(VIEWER, vec![research]);
            let known = |world: &WorldSnapshot| {
                let mut all = world.players.iter().filter(|p| p.id == VIEWER);
                all.any(|p| p.researched_techs.iter().any(|t| *t == id))
            };
            assert!(self.until(120, 10, known), "no better ships");
        }
        let warship = EntityType::Unit(UnitType::Warship);
        while self.own(VIEWER, warship).len() < 3 {
            self.supply();
            self.make_room(VIEWER);
            self.wait(1);
            let before = self.own(VIEWER, warship).len();
            let unit_type = UnitType::Warship;
            let queue = GameCommand::QueueUnit {
                building: yard,
                unit_type,
            };
            self.order(VIEWER, vec![queue]);
            let built = |world: &WorldSnapshot| {
                let all = world.entities.iter();
                let mine = all.filter(|e| e.owner == Some(VIEWER) && e.entity_type == warship);
                mine.count() > before
            };
            assert!(self.until(60, 10, built), "a ship was not built");
        }
    }

    /// The viewer's warship that the rival's squadrons have the shortest way
    /// to. Its own computer may have sent it anywhere.
    fn nearest_ship(&self) -> EntityId {
        let from = self.place(self.bases[1]);
        let ships = self.own(VIEWER, EntityType::Unit(UnitType::Warship));
        let away = |ship: &&EntitySnapshot| at(ship).distance(from);
        let nearest = ships.iter().min_by(|a, b| away(a).total_cmp(&away(b)));
        nearest.expect("a fleet").id
    }

    /// Have one of a side's squadrons go and see `place`, if nobody of theirs
    /// has been there.
    fn look_at(&mut self, side: usize, place: Vec2) {
        let player = self.sides()[side];
        let (x, z) = (place.x.round() as i32, place.y.round() as i32);
        if self.runtime.has_seen(player, x, z) {
            return;
        }
        self.train(side, 1);
        self.cover(side, place);
        for _ in 0..60 {
            if self.runtime.has_seen(player, x, z) {
                self.all_home();
                return;
            }
            self.wait(1);
        }
        panic!("nobody got to see {place}");
    }

    fn cover(&mut self, side: usize, place: Vec2) {
        let order = GameCommand::Cover {
            bases: vec![self.bases[side]],
            target_x: place.x,
            target_z: place.y,
        };
        self.order(self.sides()[side], vec![order]);
    }

    fn stand_down(&mut self, side: usize) {
        let entities = vec![self.bases[side]];
        self.order(self.sides()[side], vec![GameCommand::Stop { entities }]);
    }

    fn all_home(&mut self) {
        self.stand_down(0);
        self.stand_down(1);
        self.supply();
        let ready = |world: &WorldSnapshot| {
            let mut all = world.entities.iter().filter_map(|e| e.air);
            all.all(|air| air.phase == AirPhase::Ready)
        };
        assert!(
            self.until(120, 10, ready),
            "the squadrons did not come home"
        );
    }

    fn raid(&mut self, side: usize, place: Vec2) {
        let order = GameCommand::Raid {
            bases: vec![self.bases[side]],
            target_x: place.x,
            target_z: place.y,
            squadrons: None,
        };
        self.order(self.sides()[side], vec![order]);
    }

    /// The shot of `subject`.
    fn play(&mut self, subject: &str) -> Shot {
        let subject = super::hud::named(subject);
        self.film.clear();
        if subject == "wrecks" {
            self.keep = self.keep.max(LONG_LEAD as usize);
        }
        let base = self.bases[0];
        let mut shot = Shot {
            film: VecDeque::new(),
            lead: LEAD,
            selected: vec![base],
            focus: self.place(base),
            zoom: 1.0,
            armed: None,
        };
        let flying = |world: &WorldSnapshot, base: EntityId| -> Vec<EntitySnapshot> {
            let all = world.entities.iter();
            all.filter(|e| e.airborne() && e.air.is_some_and(|air| air.base == Some(base)))
                .cloned()
                .collect()
        };
        match subject {
            // The airfield's card with nothing in it, and with one squadron
            // just back, one ready and one in training.
            "empty" => self.play_out(),
            // Everyone at home, and nothing in front of it.
            "apron" => {
                self.train(0, 3);
                self.all_home();
                shot.selected = vec![];
                shot.zoom = 0.6;
                self.play_out();
            }
            // Going round near home, seen from close by.
            "turn" => {
                self.train(0, 3);
                self.all_home();
                let place = self.place(base) + Vec2::new(-11.0, 6.0);
                self.cover(0, place);
                self.until(9, 1, |_| false);
                let out = flying(self.world(), base);
                shot.selected = vec![];
                shot.focus = place;
                if let Some(first) = out.first() {
                    shot.focus = at(first);
                }
                shot.zoom = 0.6;
            }
            "card" => {
                self.train(0, 1);
                let near = self.place(base) + Vec2::splat(12.0);
                self.cover(0, near);
                self.wait(3);
                self.stand_down(0);
                self.until(30, 1, |world| flying(world, base).is_empty());
                self.train(0, 2);
                self.supply();
                self.make_room(VIEWER);
                self.wait(1);
                self.order(
                    VIEWER,
                    vec![GameCommand::QueueUnit {
                        building: base,
                        unit_type: UnitType::Squadron,
                    }],
                );
                self.until(5, 1, |_| false);
            }
            "gun" => {
                self.defend();
                shot.selected = vec![self.guns[2]];
                shot.focus = self.place(self.guns[2]);
                shot.zoom = 1.3;
                self.play_out();
            }
            // Choosing what to raid, what to cover, and a place too far,
            // toward the middle of the map.
            "aim" | "cover_aim" | "far" => {
                self.defend();
                self.train(0, 2);
                self.all_home();
                let mark = self.place(self.mark);
                let home = self.place(base);
                let out = (mark - home).normalize_or(Vec2::X);
                let (armed, place) = match subject {
                    "aim" => (Armed::Raid, mark),
                    "far" => (
                        Armed::Raid,
                        home - home.normalize_or(Vec2::X) * (reach() + 6.0),
                    ),
                    _ => (Armed::Cover, home + out * 34.0),
                };
                shot.armed = Some((armed, place));
                shot.focus = place;
                shot.zoom = if subject == "cover_aim" { 1.9 } else { 1.5 };
                self.play_out();
            }
            // On the way, over the target, and the guns' work.
            "raid" | "bombs" | "shot_down" | "wrecks" => {
                self.defend();
                self.train(0, 3);
                self.all_home();
                let (mark, home) = (self.place(self.mark), self.place(base));
                self.raid(0, mark);
                let half = home.distance(mark) * 0.5;
                let mut left = 0;
                let mut last = Vec::new();
                let mut fell = None;
                let came = match subject {
                    "raid" => self.until(60, 1, |world| {
                        let out = flying(world, base);
                        out.iter().any(|e| at(e).distance(home) > half)
                    }),
                    "bombs" => {
                        self.until(60, 1, |world| {
                            let out = flying(world, base);
                            out.iter()
                                .filter(|e| e.air.is_some_and(|a| !a.laden))
                                .count()
                                >= 2
                        }) && self.until(1, 1, |_| {
                            left += 1;
                            left >= 5
                        })
                    }
                    _ => {
                        let all = |world: &WorldSnapshot| {
                            let everyone = world.entities.iter();
                            everyone
                                .filter(|e| e.air.is_some_and(|a| a.base == Some(base)))
                                .count()
                        };
                        let before = all(self.world());
                        let after = if subject == "wrecks" { 62 } else { 9 };
                        // As often as it takes to lose one.
                        (0..4).any(|times| {
                            if times > 0 {
                                self.all_home();
                                self.raid(0, mark);
                            }
                            self.until(60, 1, |world| {
                                let now = flying(world, base);
                                let lost = |e: &&EntitySnapshot| now.iter().all(|n| n.id != e.id);
                                fell = last.iter().find(lost).map(at);
                                last = now;
                                all(world) < before
                            })
                        }) && self.until(4, 1, |_| {
                            left += 1;
                            left >= after
                        })
                    }
                };
                assert!(came, "the raid came to nothing");
                let out = flying(self.world(), base);
                let lead = out
                    .iter()
                    .min_by(|a, b| at(a).distance(mark).total_cmp(&at(b).distance(mark)));
                shot.focus = match (subject, lead) {
                    ("raid", Some(lead)) => at(lead),
                    ("wrecks", _) => fell.unwrap_or(mark),
                    _ => mark,
                };
                shot.zoom = if subject == "wrecks" { 0.6 } else { 0.9 };
            }
            // Standing cover, with the first of them over it.
            "cover" => {
                self.train(0, 3);
                self.all_home();
                let home = self.place(base);
                let out = (self.place(self.mark) - home).normalize_or(Vec2::X);
                let place = home + out * 26.0;
                self.cover(0, place);
                self.until(14, 1, |_| false);
                shot.focus = place;
                shot.zoom = 1.8;
            }
            // The rival's turn: word of their raid, and squadrons that go up
            // from home to meet it.
            "alarm" | "dogfight" => {
                self.defend();
                self.train(0, 2);
                let theirs = self.bases[1];
                let home = self.place(base);
                let mut mine: Vec<(f32, EntityId)> = self
                    .world()
                    .entities
                    .iter()
                    .filter(|e| e.owner == Some(VIEWER) && e.construction.is_none())
                    .filter(|e| {
                        use BuildingType::{Airfield, AntiAirGun, Farm};
                        matches!(e.entity_type, EntityType::Building(kind)
                            if !kind.is_wall() && ![Airfield, AntiAirGun, Farm].contains(&kind))
                    })
                    .map(|e| (at(e).distance(home), e.id))
                    .collect();
                mine.sort_by(|a, b| a.0.total_cmp(&b.0));
                let target = mine[0].1;
                let place = self.place(target);
                self.look_at(1, place);
                self.train(1, 3);
                self.all_home();
                self.raid(1, place);
                let near = if subject == "alarm" { 36.0 } else { 14.0 };
                let came = self.until(60, 1, |world| {
                    let out = flying(world, theirs);
                    out.iter().any(|e| at(e).distance(place) < near)
                });
                assert!(came, "the rival's raid came to nothing");
                shot.selected = vec![];
                shot.focus = place;
                if subject == "dogfight" {
                    let out = flying(self.world(), theirs);
                    shot.focus = out.first().map_or(place, at);
                }
            }
            // An age later, for the rival and their guns too: the upgrade,
            // and what it brings.
            "modern" | "modern_card" => {
                self.defend();
                self.train(0, 3);
                for player in self.sides() {
                    let age = AgeId::new("modern_age");
                    self.order(player, vec![GameCommand::ReachAge { age }]);
                }
                self.wait(1);
                self.supply();
                let mut resources = ResourceBundle::ZERO;
                resources.knowledge = 300;
                self.order(VIEWER, vec![GameCommand::GrantResources { resources }]);
                self.wait(1);
                if subject == "modern" {
                    self.order(
                        VIEWER,
                        vec![GameCommand::ResearchTech {
                            building: base,
                            tech_id: TechId::new("squadron_2".to_owned()),
                        }],
                    );
                    let known = |world: &WorldSnapshot| {
                        let mut all = world.players.iter();
                        all.any(|p| {
                            p.id == VIEWER && p.researched_techs.iter().any(|t| t == "squadron_2")
                        })
                    };
                    assert!(self.until(90, 10, known), "the upgrade was not researched");
                    self.all_home();
                    self.raid(0, self.place(self.mark));
                    let home = self.place(base);
                    let out = self.until(60, 1, |world| {
                        let out = flying(world, base);
                        out.iter().any(|e| at(e).distance(home) > 26.0)
                    });
                    assert!(out, "nobody took off");
                    let out = flying(self.world(), base);
                    shot.focus = out.first().map_or(home, at);
                } else {
                    self.play_out();
                }
            }
            // Three Destroyers of the viewer's, and a raid on one of them.
            "escort" => {
                self.fleet();
                self.train(1, 3);
                let place = self.place(self.nearest_ship());
                self.look_at(1, place);
                self.all_home();
                let ship = self.nearest_ship();
                self.raid(1, self.place(ship));
                let theirs = self.bases[1];
                let away = self.place(ship).distance(self.place(theirs));
                info!("Air scene: a ship {away:.0} tiles from the airfield");
                let came = self.until(90, 1, |world| {
                    let ship = world.entities.iter().find(|e| e.id == ship).map(at);
                    let out = flying(world, theirs);
                    ship.is_some_and(|ship| out.iter().any(|e| at(e).distance(ship) < 5.0))
                });
                assert!(came, "nobody came for the ships");
                shot.selected = vec![ship];
                shot.focus = self.place(ship);
                shot.zoom = 0.9;
            }
            // Those who build it, for the building menu.
            "builders" => {
                let mut citizens = self.own(VIEWER, EntityType::Unit(UnitType::Citizen));
                citizens.sort_by_key(|e| {
                    e.citizen
                        .as_ref()
                        .is_none_or(|c| c.activity != CitizenActivity::Idle)
                });
                shot.selected = citizens.iter().take(4).map(|e| e.id).collect();
                self.supply();
                self.play_out();
            }
            _ => panic!("no air scene shows {subject}"),
        }
        if self.keep == SEQUENCE as usize {
            let mut left = AFTER;
            self.until(AFTER, 1, |_| {
                left -= 1;
                left == 0
            });
        }
        shot.film = std::mem::take(&mut self.film);
        shot.lead = shot.film.len() as u32;
        shot
    }

    /// A second of whatever is going on.
    fn play_out(&mut self) {
        self.until(1, 1, |_| false);
    }
}
