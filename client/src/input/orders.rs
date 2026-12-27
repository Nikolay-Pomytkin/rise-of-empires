//! Local order feedback. The clicked goal belongs to the player. The sim
//! can spread a group and retarget each member independently, and does not
//! transmit those private pathfinding waypoints. It does say which orders
//! wait their turn (`WorldSnapshot::waiting`): one that leaves the list is
//! the unit's goal from then on.
use std::collections::{BTreeMap, BTreeSet};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, Painter, Pos2, Shape, Stroke};
use serde::{Deserialize, Serialize};
use shared::{
    CitizenActivity, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerId, UnitOrder,
    UnitType, WorldSnapshot, MOST_WAITING,
};

use super::{lookup, SelectionState};
use crate::camera::MainCamera;
use crate::iso::grid_to_screen;
use crate::presentation::{SimVisual, VisualMap};
use crate::session::{MatchInfo, SimSession};
use crate::ui::theme::palette;

const BRACKET_SECONDS: f32 = 0.5;
const NOTICE_SECONDS: f32 = 1.65;
const RED: Color32 = Color32::from_rgb(255, 89, 65);
const INK: Color32 = Color32::from_rgba_premultiplied(13, 14, 18, 215);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
enum Goal {
    Ground([f32; 2]),
    Enter(EntityId),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct March {
    goal: Goal,
    last_motion: u64,
    /// Leave room for the outside ranks of a formation when deciding
    /// whether somebody stopped a long way short.
    tolerance: f32,
}
pub(crate) type Marches = BTreeMap<EntityId, March>;

impl March {
    /// One of `group` sent to `goal` at `tick`.
    fn new(goal: Goal, group: usize, tick: u64) -> Self {
        Self {
            goal,
            last_motion: tick,
            tolerance: 1.5 + 1.5 * (group as f32).sqrt(),
        }
    }
}

#[derive(Default)]
pub(crate) struct Feedback {
    pub marches: Marches,
    /// Units given an order that replaces those the world shows them to have
    /// waiting. It may show them a little longer, but they won't be carried
    /// out.
    replaced: BTreeSet<EntityId>,
    /// Local input only. Coalesce a frame of orders into one acknowledgement.
    pub(crate) orders: u64,
    /// A spokesperson for the last local unit order, for audio only.
    pub(crate) reply: Option<(EntityId, crate::sound::Cue)>,
    /// Include attacks queued with Shift. The marker on a target misses
    /// attack-moves and can outlast the click that raised it.
    pub(crate) attack_orders: u64,
    /// Those of them that were deals at a market, which sound of coins.
    pub(crate) deals: u64,
    /// Clicks and orders that could not be done, for the sound of it.
    pub(crate) refusals: u64,
    attack: Option<(EntityId, f32)>,
    notice: Option<(&'static str, f32)>,
    /// Foundations the player took back: gone by their own order, so no
    /// loss (`ui/event_log.rs`).
    pub(crate) taken_back: BTreeSet<EntityId>,
}

impl Feedback {
    pub(super) fn explain(&mut self, note: Option<&'static str>) {
        if note.is_some() {
            self.refuse();
        }
        self.notice = note.map(|text| (text, 0.0));
    }

    #[cfg(test)]
    pub(super) fn said(&self) -> Option<&'static str> {
        self.notice.map(|(text, _)| text)
    }

    /// Something the player asked for can't be done. Whoever refused it
    /// shows why; this only makes it heard.
    pub(crate) fn refuse(&mut self) {
        self.refusals = self.refusals.wrapping_add(1);
    }

    pub(super) fn tick(&mut self, dt: f32) {
        fn advance<T>(entry: &mut Option<(T, f32)>, dt: f32, limit: f32) {
            if let Some((_, age)) = entry {
                *age += dt;
                if *age >= limit {
                    *entry = None;
                }
            }
        }
        advance(&mut self.attack, dt, BRACKET_SECONDS);
        advance(&mut self.notice, dt, NOTICE_SECONDS);
    }

    /// Both minimap and world clicks pass through SimSession::enqueue.
    /// `world` is as the player sees it when they give the order.
    pub(crate) fn issued(&mut self, command: &GameCommand, world: Option<&WorldSnapshot>) {
        use GameCommand::*;
        self.orders = self.orders.wrapping_add(1);
        self.reply = crate::sound::Cue::reply_to(command);
        if matches!(
            command,
            Attack { .. }
                | AttackMove { .. }
                | Queue {
                    order: UnitOrder::Attack(_) | UnitOrder::AttackMove { .. },
                    ..
                }
        ) {
            self.attack_orders = self.attack_orders.wrapping_add(1);
        }
        if matches!(command, Exchange { .. }) {
            self.deals = self.deals.wrapping_add(1);
        }
        let tick = world.map_or(0, |world| world.tick);
        if let (Some(world), Some(units)) = (world, command.redirects()) {
            let waits = |id: &&EntityId| !world.waiting_for(**id).is_empty();
            self.replaced.extend(units.iter().filter(waits));
        }
        let (ids, goal) = match command {
            Move {
                entities,
                target_x,
                target_z,
                ..
            }
            | AttackMove {
                entities,
                target_x,
                target_z,
            } => (entities, Some(Goal::Ground([*target_x, *target_z]))),
            Garrison { entities, building } => (entities, Some(Goal::Enter(*building))),
            Attack { entities, target } => {
                self.attack = Some((*target, 0.0));
                (entities, None)
            }
            Work { entities, .. }
            | Stop { entities }
            | Delete { entities }
            | Patrol { entities, .. } => (entities, None),
            Build { builders, .. } | BuildWall { builders, .. } => (builders, None),
            Fish { boats, .. } => (boats, None),
            Explore { scouts } => (scouts, None),
            Trade { caravans, .. } => (caravans, None),
            Exploit { merchants, .. } => (merchants, None),
            CancelFoundation { sites } => {
                self.taken_back.extend(sites);
                return;
            }
            Queue { order, .. } => {
                // What they are doing now goes on.
                if let UnitOrder::Attack(target) = order {
                    self.attack = Some((*target, 0.0));
                }
                return;
            }
            _ => return,
        };
        for &id in ids {
            self.send(id, goal.map(|goal| March::new(goal, ids.len(), tick)));
        }
    }

    fn send(&mut self, unit: EntityId, march: Option<March>) {
        match march {
            Some(march) => self.marches.insert(unit, march),
            None => self.marches.remove(&unit),
        };
    }

    /// Follow the orders that waited in `before` and are under way in `world`.
    fn take_up(&mut self, before: &WorldSnapshot, world: &WorldSnapshot, me: PlayerId) {
        for waited in &before.waiting {
            let id = waited.unit;
            if lookup(world, id).is_none_or(|unit| unit.owner != Some(me)) {
                continue;
            }
            // How many are off the front of the list. The last of them is
            // what the unit does now: those before it were passed over.
            let old = &waited.orders;
            let gone = (0..old.len())
                .find(|&gone| world.waiting_for(id).starts_with(&old[gone..]))
                .unwrap_or(old.len());
            let Some(started) = gone.checked_sub(1).map(|last| old[last]) else {
                continue;
            };
            if self.replaced.contains(&id) {
                if gone == old.len() {
                    self.replaced.remove(&id);
                }
                continue;
            }
            let goal = match started {
                UnitOrder::Move { x, z, .. } | UnitOrder::AttackMove { x, z } => {
                    Some(Goal::Ground([x, z]))
                }
                UnitOrder::Garrison(building) => Some(Goal::Enter(building)),
                _ => None,
            };
            let group = || {
                let with = |other: &&shared::WaitingOrders| other.orders.contains(&started);
                before.waiting.iter().filter(with).count()
            };
            self.send(id, goal.map(|goal| March::new(goal, group(), world.tick)));
        }
        self.replaced
            .retain(|&id| !world.waiting_for(id).is_empty());
    }

    pub(crate) fn observe(
        &mut self,
        world: &WorldSnapshot,
        previous: Option<&WorldSnapshot>,
        me: PlayerId,
        rate: u32,
    ) {
        if let Some(before) = previous {
            self.take_up(before, world, me);
        }
        let mut stopped_short = false;
        self.marches.retain(|&id, march| {
            let Some(unit) = lookup(world, id) else {
                return false;
            };
            if unit.owner != Some(me)
                || unit.inside.is_some()
                || unit
                    .citizen
                    .as_ref()
                    .is_some_and(|task| task.activity == CitizenActivity::ToShelter)
                || !matches!(unit.entity_type, EntityType::Unit(_))
            {
                return false;
            }
            match march.goal {
                Goal::Enter(building)
                    if !lookup(world, building).is_some_and(|b| b.owner == Some(me)) =>
                {
                    return false
                }
                Goal::Ground(point)
                    if position(unit).distance_squared(Vec2::from(point)) < 0.04 =>
                {
                    return false
                }
                _ => {}
            }
            // Formation members stop at individual spots. Allow time for
            // network latency and pauses in a column, measured in sim ticks.
            if unit.combat.is_some()
                || previous
                    .and_then(|p| lookup(p, id))
                    .is_some_and(|old| old.position != unit.position)
            {
                march.last_motion = world.tick;
            }
            if world.tick.saturating_sub(march.last_motion) < u64::from(rate.max(1)) * 2 {
                return true;
            }
            if let Goal::Ground(point) = march.goal {
                stopped_short |= position(unit).distance(Vec2::from(point)) > march.tolerance;
            }
            false
        });
        // Report what was observed, never infer a hidden wall or who owns it.
        if stopped_short && self.notice.is_none() {
            // Not an answer to a click, so it isn't heard as a refusal.
            self.notice = Some(("Movement stopped short of the destination", 0.0));
        }
    }
}

fn position(entity: &EntitySnapshot) -> Vec2 {
    Vec2::new(entity.position[0], entity.position[2])
}

/// Combat is live, even when acquired en route. Never recover an enemy
/// position from the snapshot. Its visible sprite is the only valid anchor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Destination {
    Point(u32, u32),
    Target(EntityId),
}

impl Destination {
    fn point(to: Vec2) -> Self {
        let half = crate::iso::MAP_HALF as f32;
        Self::Point(
            to.x.clamp(-half, half).to_bits(),
            to.y.clamp(-half, half).to_bits(),
        )
    }
}

fn destination(
    unit: &EntitySnapshot,
    session: &SimSession,
    world: &WorldSnapshot,
    info: &MatchInfo,
) -> Option<Destination> {
    if let Some(combat) = unit.combat {
        return Some(Destination::Target(combat.target));
    }
    let building = |id| {
        lookup(world, id)
            .filter(|b| b.owner == unit.owner)
            .map(position)
    };
    let to = if let Some(march) = session.feedback.marches.get(&unit.id) {
        match march.goal {
            Goal::Ground(point) => Vec2::from(point),
            Goal::Enter(id) => building(id)?,
        }
    } else if let Some(task) = &unit.citizen {
        if !matches!(
            task.activity,
            CitizenActivity::ToSite | CitizenActivity::ToWork | CitizenActivity::ToShelter
        ) {
            return None;
        }
        building(task.building?)?
    } else if let Some(t) = unit.trade {
        building(if t.heading_away { t.away } else { t.home })?
    } else if let Some(f) = unit.fishing.filter(|f| !f.casting) {
        let [x, _, z] = info.node(f.node)?.position;
        Vec2::new(x, z)
    } else if let Some(c) = unit.merchant.filter(|c| !c.deployed) {
        Vec2::from(info.rare_site(c.site)?.at())
    } else {
        return None;
    };
    Some(Destination::point(to))
}

/// Where an order that waits takes a unit of `owner`'s, if it says.
fn waits_for(
    order: &UnitOrder,
    owner: Option<PlayerId>,
    world: &WorldSnapshot,
    info: &MatchInfo,
) -> Option<Destination> {
    let to = match *order {
        UnitOrder::Attack(target) => return Some(Destination::Target(target)),
        UnitOrder::Work(id) | UnitOrder::Garrison(id) | UnitOrder::Trade(id) => {
            position(lookup(world, id).filter(|b| b.owner == owner)?)
        }
        UnitOrder::Fish(node) => {
            let [x, _, z] = info.node(node)?.position;
            Vec2::new(x, z)
        }
        UnitOrder::Exploit(site) => Vec2::from(info.rare_site(site)?.at()),
        _ => Vec2::from(order.place()?),
    };
    Some(Destination::point(to))
}

/// The lines over the map: where the selected units are going, and where
/// the orders that wait take them from there.
#[derive(Default)]
pub(crate) struct Routes {
    /// One line from the centre of each group to the single shared marker.
    now: BTreeMap<Destination, (Vec2, u32)>,
    /// From one goal to the next, once however many units go that way.
    then: BTreeSet<(Destination, Destination)>,
}

impl Routes {
    pub(super) fn clear(&mut self) {
        self.now.clear();
        self.then.clear();
    }

    fn is_empty(&self) -> bool {
        self.now.is_empty()
    }

    /// Whether they show an attack on `enemy`, now or later.
    pub(crate) fn end_at(&self, enemy: EntityId) -> bool {
        let goal = Destination::Target(enemy);
        self.now.contains_key(&goal) || self.then.iter().any(|(_, to)| *to == goal)
    }
}

/// Whether anything selected has orders waiting.
pub(super) fn any_waiting(session: &SimSession, selection: &SelectionState) -> bool {
    session.current.as_ref().is_some_and(|world| {
        let waits = |&id: &EntityId| !world.waiting_for(id).is_empty();
        !world.waiting.is_empty() && selection.selected.iter().any(waits)
    })
}

/// Whether any of `units` that would carry it out can take one more order.
pub(super) fn room_for(world: &WorldSnapshot, units: &[EntityId], order: &UnitOrder) -> bool {
    let work = matches!(
        order,
        UnitOrder::Work(_) | UnitOrder::Build { .. } | UnitOrder::BuildWall { .. }
    );
    let citizen = |id| {
        lookup(world, id).is_some_and(|e| e.entity_type == EntityType::Unit(UnitType::Citizen))
    };
    let mut whose = units.iter().filter(|&&id| !work || citizen(id)).peekable();
    // With nobody to carry it out, that is what is wrong with it.
    whose.peek().is_none() || whose.any(|&id| world.waiting_for(id).len() < MOST_WAITING)
}

pub(super) fn inspect(
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut input: ResMut<super::InputState>,
) {
    if !input.inspect || input.dragging || input.right_press.is_some() {
        input.routes.clear();
        return;
    }
    groups(&session, &selection, &mut input.routes);
}

fn groups(session: &SimSession, selection: &SelectionState, groups: &mut Routes) {
    groups.clear();
    let (Some(info), Some(world)) = (&session.info, &session.current) else {
        return;
    };
    for &id in &selection.selected {
        let Some(unit) = lookup(world, id) else {
            continue;
        };
        if unit.owner != Some(selection.active_player)
            || unit.inside.is_some()
            || !matches!(unit.entity_type, EntityType::Unit(_))
        {
            continue;
        }
        let waiting = world.waiting_for(id).iter();
        let mut last = None;
        for goal in destination(unit, session, world, info)
            .into_iter()
            .chain(waiting.filter_map(|order| waits_for(order, unit.owner, world, info)))
        {
            match last {
                // From where it stands.
                None => {
                    let (total, count) = groups.now.entry(goal).or_insert((Vec2::ZERO, 0));
                    *total += position(unit);
                    *count += 1;
                }
                Some(last) if last != goal => {
                    groups.then.insert((last, goal));
                }
                Some(_) => {}
            }
            last = Some(goal);
        }
    }
}

pub(super) fn draw(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    input: Res<super::InputState>,
    settings: Res<crate::settings::Settings>,
    map: Res<VisualMap>,
    sprites: Query<(&SimVisual, &Transform)>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let feedback = &session.feedback;
    if input.routes.is_empty() && feedback.attack.is_none() && feedback.notice.is_none() {
        return;
    }
    let (Ok(ctx), Ok((cam, transform))) = (contexts.ctx_mut(), camera.single()) else {
        return;
    };
    let painter = ctx.layer_painter(egui::LayerId::background());
    let project = |world: Vec2| {
        let p =
            cam.world_to_viewport(transform, world.extend(0.0)).ok()? / settings.ui_scale.max(0.1);
        Some(pos2(p.x, p.y))
    };
    let target = |id| {
        let (visual, tr) = sprites.get(map.root(id)?).ok()?;
        if !visual.revealed {
            return None;
        }
        let ground = tr.translation.truncate();
        // Pick bounds include space for a weapon swing and all facings.
        // Use the contact width and body height for animated units.
        let (min, max) = if matches!(visual.kind, EntityType::Unit(_)) {
            let half = map.footprint(id)? * 0.5;
            (
                Vec2::new(-half, -half * 0.2),
                Vec2::new(half, map.bar_height(id)? - 5.),
            )
        } else {
            (visual.pick.min, visual.pick.max)
        };
        let rect = egui::Rect::from_two_pos(project(ground + min)?, project(ground + max)?);
        Some((project(ground)?, rect))
    };
    let place = |goal| match goal {
        Destination::Point(x, z) => project(grid_to_screen(f32::from_bits(x), f32::from_bits(z))),
        Destination::Target(id) => target(id).map(|(ground, _)| ground),
    };
    let route = |start: Option<Pos2>, goal: Destination, gold: Color32| {
        let Some(end) = place(goal) else {
            return;
        };
        let colour = match goal {
            Destination::Point(..) => gold,
            Destination::Target(_) => RED,
        };
        if let Some(start) = start {
            guide(&painter, start, end, colour);
        }
        if matches!(goal, Destination::Point(..)) {
            let d = vec2(7., 0.);
            let v = vec2(0., 5.);
            painter.add(Shape::convex_polygon(
                vec![end - d, end - v, end + d, end + v],
                INK,
                Stroke::new(1.6, gold),
            ));
            painter.circle_filled(end, 1.6, palette::PARCHMENT);
        }
    };
    // What waits lies under what is under way.
    for &(from, goal) in &input.routes.then {
        route(place(from), goal, palette::GOLD);
    }
    for (&goal, &(sum, count)) in &input.routes.now {
        let origin = sum / count as f32;
        let start = project(grid_to_screen(origin.x, origin.y));
        route(start, goal, palette::GOLD_BRIGHT);
    }
    if let Some((id, age)) = feedback.attack {
        if let Some((_, rect)) = target(id) {
            brackets(&painter, rect, age / BRACKET_SECONDS);
        }
    }
    if let Some((text, age)) = feedback.notice {
        let viewport = ctx.viewport_rect();
        let centre = pos2(viewport.center().x, viewport.height() * 0.29);
        let fade = ((NOTICE_SECONDS - age) / 0.28).clamp(0., 1.);
        let label = painter.layout_no_wrap(
            text.into(),
            egui::FontId::proportional(15.),
            palette::PARCHMENT.gamma_multiply(fade),
        );
        let r = egui::Rect::from_center_size(centre, label.size());
        painter.rect(
            r.expand2(vec2(12., 6.)),
            3.,
            palette::HUD.gamma_multiply(fade),
            Stroke::new(1., palette::DANGER.gamma_multiply(fade)),
            egui::StrokeKind::Outside,
        );
        painter.galley(r.min, label, Color32::WHITE);
    }
}

fn guide(p: &Painter, from: Pos2, to: Pos2, colour: Color32) {
    if !from.is_finite() || !to.is_finite() || from.distance(to) < 22. {
        return;
    }
    let step = (to - from).normalized();
    let points = [from + step * 10., to - step * 10.];
    for (width, ink) in [(3., INK.gamma_multiply(0.65)), (1.35, colour)] {
        p.extend(Shape::dashed_line(&points, Stroke::new(width, ink), 7., 5.));
    }
}

fn brackets(p: &Painter, rect: egui::Rect, t: f32) {
    // Close briskly, hold the target in view, then dissolve in place.
    let offset = 3. + 14. * (1. - t / 0.54).max(0.).powi(3);
    let fade = ((1. - t) / 0.36).clamp(0., 1.);
    let half = (rect.size() * 0.5).max(vec2(9., 10.)) + vec2(offset, offset);
    let arm = (rect.width() * 0.22).clamp(6., 14.);
    for (sx, sy) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
        let corner = rect.center() + vec2(sx * half.x, sy * half.y);
        let points = [
            corner - vec2(arm * sx, 0.),
            corner,
            corner - vec2(0., arm * sy),
        ];
        for (width, colour) in [(5., INK), (2.7, RED)] {
            p.add(Shape::line(
                points.to_vec(),
                Stroke::new(width, colour.gamma_multiply(fade)),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_piece;
    use shared::{CombatState, UnitType};

    fn marching() -> (SimSession, SelectionState) {
        let mut world = WorldSnapshot::new(3);
        for id in 1..=3 {
            world.entities.push(scene_piece(
                EntityId(id),
                PlayerId(if id == 3 { 2 } else { 1 }),
                EntityType::Unit(UnitType::Infantry),
                id as f32,
                0.,
            ));
        }
        let mut session = SimSession::default();
        session.start_remote(20, 1, &default(), PlayerId(1));
        session.keyframe(world);
        let selection = SelectionState {
            selected: vec![EntityId(1), EntityId(2)],
            ..default()
        };
        session.enqueue(GameCommand::Move {
            entities: selection.selected.clone(),
            target_x: 12.,
            target_z: 10.,
            facing: Some([0., 1.]),
        });
        (session, selection)
    }

    #[test]
    fn one_goal_per_group_with_independent_reassignment_and_no_enemy_orders() {
        let (mut session, mut selection) = marching();
        let mut routes = Routes::default();
        groups(&session, &selection, &mut routes);
        assert_eq!(routes.now.len(), 1);
        assert_eq!(
            routes.now[&Destination::point(Vec2::new(12., 10.))],
            (Vec2::new(3., 0.), 2)
        );
        let world = session.current.as_mut().unwrap();
        let combat = Some(CombatState {
            target: EntityId(3),
            strikes: 0,
            in_range: false,
        });
        world.entities[0].combat = combat;
        world.entities[2].combat = Some(CombatState {
            target: EntityId(1),
            strikes: 0,
            in_range: true,
        });
        selection.selected.push(EntityId(3));
        groups(&session, &selection, &mut routes);
        assert_eq!(routes.now.len(), 2);
        assert_eq!(routes.now[&Destination::Target(EntityId(3))].1, 1);
        assert!(!routes.now.contains_key(&Destination::Target(EntityId(1))));
        session.enqueue(GameCommand::Stop {
            entities: vec![EntityId(2)],
        });
        assert_eq!(session.feedback.marches.len(), 1);
        // Only the move and stop went over the wire.
        assert_eq!(session.outgoing.len(), 2);
        let encoded = ron::to_string(&session.feedback.marches).unwrap();
        assert_eq!(
            ron::from_str::<Marches>(&encoded).unwrap(),
            session.feedback.marches
        );
    }

    #[test]
    fn arrival_and_stalled_marches_expire_on_sim_ticks() {
        let (mut session, _) = marching();
        let mut next = session.current.clone().unwrap();
        next.entities[0].position = [12., 0., 10.];
        next.tick += 1;
        session.show(next.clone(), false);
        assert!(!session.feedback.marches.contains_key(&EntityId(1)));
        assert!(session.feedback.marches.contains_key(&EntityId(2)));
        next.tick += 40;
        session.show(next, false);
        assert!(session.feedback.marches.is_empty());
        assert!(session.feedback.notice.is_some());
        // Nobody clicked, so it isn't heard as a click refused is.
        assert_eq!(session.feedback.refusals, 0);
        session.feedback.tick(2.);
        assert!(session.feedback.notice.is_none());
        session.feedback.explain(Some("No"));
        assert_eq!(session.feedback.refusals, 1);
    }

    #[test]
    fn attack_replaces_the_move_and_brackets_expire_independent_of_ticks() {
        let (mut session, selection) = marching();
        session.enqueue(GameCommand::Attack {
            entities: selection.selected,
            target: EntityId(3),
        });
        assert!(session.feedback.marches.is_empty());
        session.feedback.tick(0.25);
        assert_eq!(session.feedback.attack, Some((EntityId(3), 0.25)));
        session.feedback.tick(0.25);
        assert_eq!(session.feedback.attack, None);
    }

    fn go(x: f32) -> UnitOrder {
        UnitOrder::Move {
            x,
            z: 0.,
            facing: None,
        }
    }

    /// Show the next tick, with these orders waiting for units 1 and 2.
    fn next(session: &mut SimSession, waiting: [&[UnitOrder]; 2]) {
        let mut world = session.current.clone().unwrap();
        world.tick += 1;
        world.waiting = (1..)
            .zip(waiting)
            .filter(|(_, orders)| !orders.is_empty())
            .map(|(id, orders)| shared::WaitingOrders {
                unit: EntityId(id),
                orders: orders.to_vec(),
            })
            .collect();
        session.show(world, false);
    }

    fn goal(session: &SimSession, id: u64) -> Option<Goal> {
        let march = session.feedback.marches.get(&EntityId(id))?;
        Some(march.goal)
    }

    #[test]
    fn the_lines_show_the_whole_queue_and_each_way_once() {
        let (mut session, selection) = marching();
        let point = |x: f32, z: f32| Destination::point(Vec2::new(x, z));
        let first = point(12., 10.);
        let foe = Destination::Target(EntityId(3));
        let attack = UnitOrder::Attack(EntityId(3));
        next(
            &mut session,
            [&[go(20.), attack, go(5.)], &[go(20.), go(20.), go(40.)]],
        );
        assert!(any_waiting(&session, &selection));
        let mut routes = Routes::default();
        groups(&session, &selection, &mut routes);
        assert_eq!(routes.now.len(), 1);
        let then = [
            (first, point(20., 0.)),
            (point(20., 0.), foe),
            (foe, point(5., 0.)),
            (point(20., 0.), point(40., 0.)),
        ];
        assert_eq!(routes.then, then.into());
        assert!(routes.end_at(EntityId(3)) && !routes.end_at(EntityId(2)));
        // Standing still, it starts from there.
        session.enqueue(GameCommand::Stop {
            entities: vec![EntityId(1)],
        });
        groups(&session, &selection, &mut routes);
        assert_eq!(routes.now[&point(20., 0.)], (Vec2::new(1., 0.), 1));
        assert_eq!(routes.now[&first], (Vec2::new(2., 0.), 1));
        // A rival's orders are nobody's business.
        let world = session.current.as_mut().unwrap();
        world.waiting = vec![shared::WaitingOrders {
            unit: EntityId(3),
            orders: vec![go(7.)],
        }];
        let theirs = SelectionState {
            selected: vec![EntityId(3)],
            ..default()
        };
        groups(&session, &theirs, &mut routes);
        assert!(routes.is_empty());
    }

    #[test]
    fn an_order_that_leaves_the_queue_is_where_the_unit_is_going() {
        let (mut session, _) = marching();
        let (a, b, c) = (go(20.), go(30.), go(40.));
        let ground = |x: f32| Some(Goal::Ground([x, 0.]));
        next(&mut session, [&[a, b, c], &[a, b]]);
        assert_eq!(goal(&session, 1), Some(Goal::Ground([12., 10.])));
        // One more at the end, and two at once off the front of the other.
        next(&mut session, [&[a, b, c, a], &[]]);
        assert_eq!(goal(&session, 1), Some(Goal::Ground([12., 10.])));
        assert_eq!(goal(&session, 2), ground(30.));
        next(&mut session, [&[b, c, a], &[]]);
        assert_eq!(goal(&session, 1), ground(20.));
        // A new order puts an end to it, whenever it gets there.
        session.enqueue(GameCommand::Move {
            entities: vec![EntityId(1)],
            target_x: -9.,
            target_z: 0.,
            facing: None,
        });
        next(&mut session, [&[c, a], &[]]);
        assert_eq!(goal(&session, 1), ground(-9.));
        next(&mut session, [&[b], &[]]);
        assert_eq!(goal(&session, 1), ground(-9.));
        // What was ordered after it is followed again.
        next(&mut session, [&[], &[]]);
        assert_eq!(goal(&session, 1), ground(30.));
        assert!(session.feedback.replaced.is_empty());
        // Work has a line of its own.
        next(&mut session, [&[UnitOrder::Work(EntityId(9))], &[]]);
        next(&mut session, [&[], &[]]);
        assert_eq!(goal(&session, 1), None);
    }

    #[test]
    fn units_with_a_full_queue_take_no_more() {
        let (mut session, _) = marching();
        next(&mut session, [&[go(20.); MOST_WAITING], &[go(20.)]]);
        let world = session.current.as_mut().unwrap();
        let ids = |list: &[u64]| list.iter().map(|&id| EntityId(id)).collect::<Vec<_>>();
        assert!(!room_for(world, &ids(&[1]), &go(1.)));
        assert!(room_for(world, &ids(&[1, 2]), &go(1.)));
        // A soldier's queue has nothing to do with who builds.
        let work = UnitOrder::Work(EntityId(9));
        assert!(room_for(world, &ids(&[1]), &work));
        world.entities[0].entity_type = EntityType::Unit(UnitType::Citizen);
        assert!(!room_for(world, &ids(&[1, 2]), &work));
    }
}
