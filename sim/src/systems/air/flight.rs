//! Flying: off the ground, there, back and down again.

use std::collections::BTreeMap;

use bevy_ecs::prelude::*;
use shared::{EntityId, PlayerId, COVER_RADIUS, DITCH_SECONDS, GUARD_RADIUS, RAID_WARNING};

use super::{berths, flying, mark_of, mend_per_second, oil_for, target_near, Things, TAKE_OFF_GAP};
use crate::components::*;
use crate::data::{FlightDef, GameData, PlayerModifiers, UnitDef};
use crate::world::{SimWorld, WORLD_HALF_EXTENT};
use crate::TickScheduler;

/// Radius of the circle a squadron flies over a place it covers, in tiles.
const ORBIT: f32 = 5.0;
/// This near its base, in tiles, a squadron is down.
const LANDING: f32 = 1.0;
/// A squadron after another lets it go this far from the place it covers or
/// the base it guards, in tiles.
const CHASE: f32 = 50.0;
/// This near a place where it finds nothing to bomb, in tiles, a raid gives
/// up on it.
const OVER_NOTHING: f32 = 2.0;
/// Within this of straight at where it makes for (a sine), a squadron flies
/// on as it is. So its heading stays the same number all along a straight
/// flight, and a snapshot has nothing new to say of it.
const HARDLY_OFF: f32 = 1.0e-4;
/// With no raid left to meet, squadrons up from home take on any other enemy
/// this near them, in tiles, before they go back.
const NEXT_FOE: f32 = 20.0;

/// A base, as its squadrons see it this tick.
struct Base {
    owner: PlayerId,
    at: (f32, f32),
    /// Finished, and settled under its owner.
    works: bool,
    cover: Option<(f32, f32)>,
    /// How many it has room for, and how many call it home.
    berths: u32,
    housed: u32,
    /// When the next squadron to be sent up may go: after those before it.
    next_hold: u32,
}

impl Base {
    fn open_to(&self, player: PlayerId) -> bool {
        self.owner == player && self.works
    }

    /// Have whoever goes up next wait until one that waits `hold` ticks to go
    /// up for `mission` is out of the way.
    fn follow(
        &mut self,
        hold: u32,
        mission: Mission,
        (def, flight): (&UnitDef, FlightDef),
        rate: u32,
    ) {
        let gap = match mission {
            // Evenly round the circle they are to fly.
            Mission::Cover { .. } => {
                let speed = def.speed * flight.light_percent as f32 / 100.0;
                let lap = std::f32::consts::TAU * ORBIT / speed * rate as f32;
                (lap / self.berths.max(1) as f32) as u32
            }
            _ => TAKE_OFF_GAP,
        };
        self.next_hold = self.next_hold.max(hold + gap);
    }
}

/// A squadron in the air as the tick began, as others see it.
struct Flyer {
    id: EntityId,
    owner: PlayerId,
    at: (f32, f32),
    heading: (f32, f32),
    /// Tiles it covers in a tick.
    step: f32,
    /// What it is on its way to bomb.
    raiding: Option<EntityId>,
}

/// A raid near enough what it is after that its owner is warned.
struct Threat {
    /// Which flyer.
    raider: usize,
    /// Whose thing it is after, and where that is.
    victim: PlayerId,
    at: (f32, f32),
}

/// Everyone in the air as the tick began, in id order, and the raids among
/// them near enough to be met.
struct Sky {
    flyers: Vec<Flyer>,
    threats: Vec<Threat>,
}

impl Sky {
    fn get(&self, id: EntityId) -> Option<&Flyer> {
        let index = self.flyers.binary_search_by_key(&id, |f| f.id).ok()?;
        Some(&self.flyers[index])
    }

    /// Of the raiders after something of `player`'s within `radius` of
    /// `centre`, the one nearest `here`.
    fn raider(
        &self,
        player: PlayerId,
        centre: (f32, f32),
        radius: f32,
        here: (f32, f32),
    ) -> Option<&Flyer> {
        nearest(
            here,
            self.threats
                .iter()
                .filter(|t| t.victim == player && apart(t.at, centre) <= radius)
                .map(|t| &self.flyers[t.raider]),
        )
    }

    /// Of `player`'s enemies that `wanted` accepts, the one nearest `here`.
    fn enemy(
        &self,
        player: PlayerId,
        here: (f32, f32),
        wanted: impl Fn(&Flyer) -> bool,
    ) -> Option<&Flyer> {
        nearest(
            here,
            self.flyers
                .iter()
                .filter(|f| f.owner != player && wanted(f)),
        )
    }
}

/// The nearest of `flyers` to `here`, the lower id on a tie.
fn nearest<'a>(here: (f32, f32), flyers: impl Iterator<Item = &'a Flyer>) -> Option<&'a Flyer> {
    flyers.min_by(|a, b| {
        apart(a.at, here)
            .total_cmp(&apart(b.at, here))
            .then(a.id.cmp(&b.id))
    })
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    shared::distance(a.0, a.1, b.0, b.1)
}

/// The unit vector from `a` to `b`, or `otherwise` where they are one place.
fn toward(a: (f32, f32), b: (f32, f32), otherwise: (f32, f32)) -> (f32, f32) {
    let away = apart(a, b);
    if away > 1.0e-3 {
        ((b.0 - a.0) / away, (b.1 - a.1) / away)
    } else {
        otherwise
    }
}

fn dot(a: (f32, f32), b: (f32, f32)) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

/// One tick of flying from `at` toward `goal`: `step` tiles on, turning no
/// tighter than a circle of radius `turn`. Where the goal lies inside that
/// circle it flies straight on until it can turn on to it, or it would go
/// round it for ever; and it turns about the circle's own middle, so that
/// stays put and the goal stays where it was seen to be. At the edge of the
/// map there is no straight on, so there it turns. Only arithmetic and square
/// roots, so every machine agrees.
fn fly(
    at: (f32, f32),
    heading: (f32, f32),
    goal: (f32, f32),
    step: f32,
    turn: f32,
) -> ((f32, f32), (f32, f32)) {
    let to = toward(at, goal, heading);
    let cross = heading.0 * to.1 - heading.1 * to.0;
    let ahead = dot(heading, to);
    // How far it may turn this tick: a small angle and its tangent are as
    // good as the same.
    let most = step / turn;
    let straight = |way: (f32, f32)| ((at.0 + way.0 * step, at.1 + way.1 * step), way);
    let (next, heading) = if ahead > 0.0 && cross.abs() <= HARDLY_OFF {
        straight(heading)
    } else if ahead > 0.0 && cross.abs() <= most * ahead {
        straight(to)
    } else {
        // The middle of the circle it turns on, on the goal's side.
        let side = if cross >= 0.0 { 1.0 } else { -1.0 };
        let middle = (
            at.0 - heading.1 * side * turn,
            at.1 + heading.0 * side * turn,
        );
        let on = straight(heading);
        let over_the_map = on.0 .0.abs().max(on.0 .1.abs()) <= WORLD_HALF_EXTENT;
        if apart(middle, goal) < turn * 0.98 && over_the_map {
            on
        } else {
            let length = (1.0 + most * most).sqrt();
            let (cos, sin) = (1.0 / length, most / length * side);
            let round = |v: (f32, f32)| (v.0 * cos - v.1 * sin, v.0 * sin + v.1 * cos);
            let out = round((at.0 - middle.0, at.1 - middle.1));
            let way = round(heading);
            let length = dot(way, way).sqrt();
            (
                (middle.0 + out.0, middle.1 + out.1),
                (way.0 / length, way.1 / length),
            )
        }
    };
    let edge = |v: f32| v.clamp(-WORLD_HALF_EXTENT, WORLD_HALF_EXTENT);
    ((edge(next.0), edge(next.1)), heading)
}

/// Where a squadron at `at` makes for to go round `middle` at [`ORBIT`]: a
/// point a little further round the circle than it is.
fn round(at: (f32, f32), middle: (f32, f32), heading: (f32, f32)) -> (f32, f32) {
    let out = toward(middle, at, heading);
    let ahead = (out.0 - out.1 * 0.6, out.1 + out.0 * 0.6);
    let length = (ahead.0 * ahead.0 + ahead.1 * ahead.1).sqrt();
    (
        middle.0 + ahead.0 / length * ORBIT,
        middle.1 + ahead.1 / length * ORBIT,
    )
}

type Bases<'w, 's> = Query<
    'w,
    's,
    (
        &'static SimEntity,
        &'static Owner,
        &'static SimPosition,
        &'static mut AirBase,
        Option<&'static Building>,
        Has<UnderConstruction>,
        Has<Assimilating>,
    ),
    Without<Squadron>,
>;

type Squadrons<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static SimEntity,
        &'static Owner,
        &'static Unit,
        &'static mut SimPosition,
        &'static mut Squadron,
        &'static mut Health,
        Has<Airborne>,
    ),
>;

/// Fly every squadron a tick on. See the module docs.
#[allow(clippy::too_many_arguments)]
pub fn flight_system(
    mut commands: Commands,
    tick: Res<TickScheduler>,
    game_data: Res<GameData>,
    modifiers: Res<PlayerModifiers>,
    mut sim_world: ResMut<SimWorld>,
    mut bases: Bases,
    mut squadrons: Squadrons,
    things: Things,
) {
    let mut fields: BTreeMap<EntityId, Base> = BTreeMap::new();
    for (sim, owner, at, mut base, building, site, settling) in &mut bases {
        // What its old owner told it goes with them.
        if settling && base.cover.is_some() {
            base.cover = None;
        }
        fields.insert(
            sim.id,
            Base {
                owner: owner.player_id,
                at: (at.x, at.z),
                works: !site && !settling,
                cover: base.cover,
                berths: berths(&game_data, building),
                housed: 0,
                next_hold: 0,
            },
        );
    }
    if squadrons.is_empty() {
        return;
    }
    let rate = tick.tick_rate.max(1);
    let ditch = DITCH_SECONDS * rate;

    let mut order: Vec<(EntityId, Entity)> = Vec::new();
    let mut flyers: Vec<Flyer> = Vec::new();
    for (entity, sim, owner, unit, at, squadron, health, airborne) in &squadrons {
        if health.is_dead() {
            continue;
        }
        order.push((sim.id, entity));
        let Some((def, flight)) = flying(&game_data, unit) else {
            continue;
        };
        if let Some(base) = squadron.base.and_then(|base| fields.get_mut(&base)) {
            if base.owner == owner.player_id {
                base.housed += 1;
                if !airborne && squadron.mission != Mission::None {
                    base.follow(squadron.hold, squadron.mission, (def, flight), rate);
                }
            }
        }
        if !airborne {
            continue;
        }
        let speed = modifiers
            .get(owner.player_id)
            .speed(unit.unit_type, unit.move_speed);
        let percent = if squadron.laden {
            100
        } else {
            flight.light_percent
        };
        flyers.push(Flyer {
            id: sim.id,
            owner: owner.player_id,
            at: (at.x, at.z),
            heading: squadron.heading,
            step: speed * percent as f32 / 100.0 * tick.tick_duration,
            raiding: match squadron.mission {
                Mission::Raid { target, .. } if squadron.laden => target,
                _ => None,
            },
        });
    }
    order.sort_by_key(|(id, _)| *id);
    flyers.sort_by_key(|flyer| flyer.id);
    let threats = flyers
        .iter()
        .enumerate()
        .filter_map(|(raider, flyer)| {
            let entity = sim_world.get_bevy_entity(flyer.raiding?)?;
            let (_, owner, at, ..) = things.get(entity).ok()?;
            let at = (at.x, at.z);
            // What its own side has taken since it set out is none of its
            // targets any more: nobody is to meet it there.
            let threatens = owner.player_id != flyer.owner && apart(flyer.at, at) <= RAID_WARNING;
            threatens.then_some(Threat {
                raider,
                victim: owner.player_id,
                at,
            })
        })
        .collect();
    let sky = Sky { flyers, threats };

    for (id, entity) in order {
        let Ok((_, _, owner, unit, mut at, mut squadron, mut health, airborne)) =
            squadrons.get_mut(entity)
        else {
            continue;
        };
        let me = owner.player_id;
        let Some((def, flight)) = flying(&game_data, unit) else {
            continue;
        };
        let mark = |target: EntityId| {
            sim_world
                .get_bevy_entity(target)
                .and_then(|entity| mark_of(things.get(entity).ok()?, me, def))
        };

        if !airborne {
            // With its base gone it is lost too (`death_system`).
            let Some(base) = squadron.base.and_then(|base| fields.get_mut(&base)) else {
                continue;
            };
            if (at.x, at.z) != base.at {
                *at = SimPosition::new(base.at.0, base.at.1);
            }
            if squadron.rearm > 0 {
                squadron.rearm -= 1;
            }
            if !base.open_to(me) {
                if squadron.mission != Mission::None {
                    squadron.mission = Mission::None;
                    squadron.hold = 0;
                }
                continue;
            }
            if !health.is_full() && tick.tick() % u64::from(rate) == 0 {
                let mended = mend_per_second(health.max);
                health.heal(mended);
            }
            let oil = oil_for(&flight);
            if squadron.ready() {
                // It goes up by itself to meet a raid, or to take its turn
                // over the place its base covers.
                let mission = if sky.raider(me, base.at, GUARD_RADIUS, base.at).is_some() {
                    Mission::Intercept
                } else if let Some(place) = base
                    .cover
                    .filter(|place| apart(base.at, *place) <= flight.reach)
                {
                    Mission::Cover { place }
                } else {
                    continue;
                };
                let paid_for = sim_world
                    .get_player(me)
                    .is_some_and(|state| state.can_afford(&oil));
                if !paid_for {
                    continue;
                }
                squadron.mission = mission;
                squadron.hold = base.next_hold;
                base.follow(squadron.hold, mission, (def, flight), rate);
            }
            if squadron.mission == Mission::None {
                continue;
            }
            if squadron.hold > 0 {
                squadron.hold -= 1;
                continue;
            }
            // Up it goes, if there is the oil for it.
            let goal = match squadron.mission {
                Mission::Raid { place, target } => target
                    .and_then(&mark)
                    .map_or(place, |mark| (mark.x, mark.z)),
                Mission::Cover { place } => place,
                _ => sky
                    .raider(me, base.at, GUARD_RADIUS, base.at)
                    .map_or(base.at, |raider| raider.at),
            };
            let paid = sim_world
                .get_player_mut(me)
                .is_some_and(|state| state.spend(&oil));
            if !paid {
                squadron.mission = Mission::None;
                continue;
            }
            squadron.heading = toward(base.at, goal, squadron.heading);
            squadron.laden = matches!(squadron.mission, Mission::Raid { .. });
            squadron.fuel = if squadron.laden {
                // There and back as far as it may be sent.
                (2.0 * flight.reach / def.speed * rate as f32) as u32
            } else {
                flight.cover_seconds * rate
            };
            commands.entity(entity).remove::<Inside>().insert(Airborne);
            continue;
        }

        let here = (at.x, at.z);
        // A home to go to: its own, or once that is lost the nearest other
        // with room (the lower id on a tie), which keeps a berth for it.
        let home = squadron
            .base
            .filter(|base| fields.get(base).is_some_and(|base| base.open_to(me)));
        if home.is_none() {
            let other = fields
                .iter()
                .filter(|(_, base)| base.open_to(me) && base.housed < base.berths)
                .min_by(|(a, one), (b, other)| {
                    apart(one.at, here)
                        .total_cmp(&apart(other.at, here))
                        .then(a.cmp(b))
                })
                .map(|(id, _)| *id);
            if let Some(base) = other.and_then(|other| fields.get_mut(&other)) {
                base.housed += 1;
            }
            if squadron.base.is_some() && other.is_none() && squadron.mission == Mission::Return {
                squadron.fuel = ditch;
            }
            squadron.base = other;
        }
        let base = squadron
            .base
            .and_then(|base| Some((base, fields.get(&base)?.at)));

        // Where it makes for, and whom it is after.
        let mut goal: Option<(f32, f32)> = None;
        let mut foe: Option<&Flyer> = None;
        match squadron.mission {
            Mission::Raid { place, target } => {
                squadron.fuel = squadron.fuel.saturating_sub(1);
                // With nothing to make for it goes to the place, and looks
                // about as it comes near. Nothing there: home, bombs and all.
                let away = apart(here, place);
                let found = target.and_then(&mark).or_else(|| {
                    (away <= RAID_WARNING)
                        .then(|| target_near(&things, me, def, place))
                        .flatten()
                });
                squadron.mission = Mission::Raid {
                    place,
                    target: found.map(|found| found.id),
                };
                goal = found
                    .map(|found| (found.x, found.z))
                    .or((away > OVER_NOTHING).then_some(place))
                    .filter(|_| squadron.fuel > 0);
            }
            Mission::Cover { place } => {
                foe = squadron
                    .foe
                    .and_then(|foe| sky.get(foe))
                    .filter(|foe| apart(foe.at, place) <= CHASE)
                    .or_else(|| sky.raider(me, place, COVER_RADIUS, here))
                    .or_else(|| sky.enemy(me, here, |foe| apart(foe.at, place) <= COVER_RADIUS));
                // Its time runs once it is there.
                if foe.is_some() || apart(here, place) <= COVER_RADIUS {
                    squadron.fuel = squadron.fuel.saturating_sub(1);
                }
                if squadron.fuel > 0 {
                    goal = Some(match foe {
                        Some(foe) => foe.at,
                        None if apart(here, place) > 2.0 * ORBIT => place,
                        None => round(here, place, squadron.heading),
                    });
                }
            }
            Mission::Intercept => {
                squadron.fuel = squadron.fuel.saturating_sub(1);
                let guarded = base.map_or(here, |(_, at)| at);
                foe = squadron
                    .foe
                    .and_then(|foe| sky.get(foe))
                    .filter(|foe| apart(foe.at, guarded) <= CHASE + RAID_WARNING)
                    .or_else(|| sky.raider(me, guarded, GUARD_RADIUS, here))
                    .or_else(|| {
                        sky.enemy(me, here, |foe| {
                            apart(foe.at, here) <= NEXT_FOE && apart(foe.at, guarded) <= CHASE
                        })
                    })
                    .filter(|_| squadron.fuel > 0);
                goal = foe.map(|foe| foe.at);
            }
            Mission::None | Mission::Return => {}
        }
        if goal.is_none() && squadron.mission != Mission::Return {
            // Nothing left to do there.
            squadron.mission = Mission::Return;
            squadron.fuel = ditch;
        }
        squadron.foe = foe.filter(|_| goal.is_some()).map(|foe| foe.id);

        let mut step = sky.get(id).map_or(0.0, |flyer| flyer.step);
        let mut turn = if squadron.laden {
            flight.turn
        } else {
            flight.light_turn
        };
        if let (Some(foe), Some(_)) = (foe, goal) {
            // On its tail: it keeps the other's pace instead of flying past.
            let close = apart(foe.at, here) <= def.attack_range * 0.6;
            if close && dot(foe.heading, squadron.heading) > 0.7 {
                step = step.min(foe.step);
            }
        }
        let goal = match (goal, base) {
            (Some(goal), _) => goal,
            (None, Some((base, down))) => {
                if apart(here, down) <= LANDING {
                    *at = SimPosition::new(down.0, down.1);
                    *squadron = Squadron {
                        base: Some(base),
                        rearm: flight.rearm_seconds * rate,
                        heading: squadron.heading,
                        strikes: squadron.strikes,
                        ..Squadron::default()
                    };
                    commands
                        .entity(entity)
                        .remove::<Airborne>()
                        .insert(Inside(base));
                    continue;
                }
                down
            }
            (None, None) => {
                // Nowhere to land: round and round until the fuel is gone.
                squadron.fuel = squadron.fuel.saturating_sub(1);
                if squadron.fuel == 0 {
                    health.current = 0;
                    continue;
                }
                turn = ORBIT;
                let (hx, hz) = squadron.heading;
                (here.0 - hz * 100.0, here.1 + hx * 100.0)
            }
        };
        let (next, heading) = fly(here, squadron.heading, goal, step, turn);
        *at = SimPosition::new(next.0, next.1);
        squadron.heading = heading;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fly from `at` until within `near` of `goal`: how many ticks it took.
    fn reach(
        mut at: (f32, f32),
        mut heading: (f32, f32),
        goal: (f32, f32),
        (step, turn): (f32, f32),
        near: f32,
    ) -> Option<u32> {
        for tick in 0..2_000 {
            if apart(at, goal) <= near {
                return Some(tick);
            }
            (at, heading) = fly(at, heading, goal, step, turn);
            let length = dot(heading, heading).sqrt();
            assert!((length - 1.0).abs() < 1.0e-3, "a unit heading: {length}");
        }
        None
    }

    #[test]
    fn a_squadron_gets_to_any_place_whichever_way_it_faces() {
        // Ahead, behind, abeam, and inside its own turning circle.
        for goal in [
            (40.0, 0.0),
            (-40.0, 0.0),
            (0.0, 30.0),
            (0.5, 3.0),
            (0.0, -4.0),
            (-1.0, 0.0),
        ] {
            for (step, turn) in [(0.45, 4.0), (0.5625, 1.5), (0.65, 5.0), (0.8125, 2.0)] {
                let ticks = reach((0.0, 0.0), (1.0, 0.0), goal, (step, turn), 0.6);
                assert!(ticks.is_some(), "{goal:?} at {step} turning {turn}");
            }
        }
        // Straight ahead takes no longer than the distance.
        let straight = reach((0.0, 0.0), (1.0, 0.0), (45.0, 0.0), (0.45, 4.0), 0.6);
        assert_eq!(straight, Some(99));
    }

    #[test]
    fn its_heading_changes_only_as_it_turns() {
        let goal = (93.0, 41.0);
        let (mut at, mut heading) = ((0.0, 0.0), (0.0, 1.0));
        let mut changes = 0;
        while apart(at, goal) > 1.0 {
            let before = heading;
            (at, heading) = fly(at, heading, goal, 0.45, 4.0);
            changes += u32::from(before != heading);
        }
        // Turning on to it, and a touch or two on the way.
        assert!(changes < 20, "{changes}");
    }

    #[test]
    fn it_turns_no_tighter_than_its_circle() {
        let (mut at, mut heading) = ((0.0, 0.0), (1.0, 0.0));
        let mut widest: f32 = 0.0;
        // Turned about toward a place far behind it.
        for _ in 0..60 {
            (at, heading) = fly(at, heading, (-100.0, 0.0), 0.45, 4.0);
            widest = widest.max(at.1);
        }
        assert!((7.0..9.0).contains(&widest), "about two radii: {widest}");
        assert!(heading.0 < -0.99, "and then straight at it: {heading:?}");
    }

    #[test]
    fn it_circles_over_a_place_at_an_even_distance() {
        let middle = (10.0, -4.0);
        let (mut at, mut heading) = ((-20.0, 0.0), (1.0, 0.0));
        for tick in 0..600 {
            let goal = if apart(at, middle) > 2.0 * ORBIT {
                middle
            } else {
                round(at, middle, heading)
            };
            (at, heading) = fly(at, heading, goal, 0.5625, 1.5);
            if tick > 150 {
                let out = apart(at, middle);
                assert!((ORBIT * 0.6..ORBIT * 1.4).contains(&out), "{out}");
            }
        }
    }

    #[test]
    fn it_comes_back_from_the_edge_of_the_map() {
        // Flying out, with its base inside its turning circle.
        let edge = WORLD_HALF_EXTENT;
        for (step, turn) in [(0.45, 4.0), (0.65, 5.0)] {
            for from in [(edge - 6.1, -5.4), (edge, 0.5), (edge, 3.0)] {
                let base = (edge - 2.5, 0.0);
                let ticks = reach(from, (1.0, 0.0), base, (step, turn), LANDING);
                assert!(
                    ticks.is_some_and(|ticks| ticks < 150),
                    "{from:?}: {ticks:?}"
                );
            }
        }
    }

    #[test]
    fn it_stays_over_the_map() {
        let edge = WORLD_HALF_EXTENT;
        let (at, _) = fly((edge - 0.1, 0.0), (1.0, 0.0), (edge + 50.0, 0.0), 0.8, 2.0);
        assert_eq!(at.0, edge);
    }
}
