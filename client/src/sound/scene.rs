//! Sound follows the viewed player. Only the player's own alerts and UI
//! acknowledgements are global. Never infer a target's location from a shot.
use bevy::prelude::*;
use shared::{AgeId, BuildingType, CitizenActivity, EntityId, EntityType, PlayerId, UnitType};

use super::{Cue, Requests, Source, WorldSound};
use crate::fog::FogOfWar;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::session::SimSession;
use crate::ui::BattleNews;

pub(super) struct Listener {
    pub center: Vec2,
    pub half: Vec2,
    pub zoom: f32,
}

impl Listener {
    fn source(&self, position: Vec2) -> Option<Source> {
        let relative = (position - self.center) / self.half;
        let edge = relative.abs().max_element();
        if !relative.is_finite() || edge >= 1.0 {
            return None;
        }
        let zoom_gain = self.zoom.recip().clamp(0.18, 1.12);
        Some(Source {
            volume: zoom_gain * (1.0 - edge * edge),
            pan: 0.85 * relative.x,
        })
    }
}

#[derive(Default)]
pub(super) struct Scene {
    last: Option<(u64, PlayerId, u32, u64)>,
    selected: Vec<EntityId>,
    orders: u64,
    progress: Option<(AgeId, usize)>,
    alarm: bool,
}

impl Scene {
    /// A load, seek, point-of-view change or server correction is a new
    /// baseline. A repeated tick can still contain an order or a landing.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn collect<'a>(
        &mut self,
        session: &SimSession,
        selection: &SelectionState,
        news: &BattleNews,
        fog: Option<&FogOfWar>,
        listener: Listener,
        events: impl Iterator<Item = &'a WorldSound>,
        requests: &mut Requests,
    ) -> bool {
        let (Some(now), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
            return false;
        };
        let me = selection.active_player;
        let jumps = session.watching.as_ref().map_or(0, |play| play.jumps);
        let previous = self.last.replace((session.seed, me, jumps, now.tick));
        let continuing = previous.is_some_and(|(seed, player, seek, tick)| {
            (seed, player, seek) == (session.seed, me, jumps)
                && now.tick >= tick
                && now.tick - tick <= u64::from(session.tick_rate)
        });
        let new_tick = previous.is_none_or(|p| p.3 != now.tick);
        let jump = !continuing
            || new_tick
                && session
                    .previous
                    .as_ref()
                    .is_some_and(|p| p.tick == now.tick);
        let ordered = self.orders != session.feedback.orders;
        self.orders = session.feedback.orders;
        if !jump && ordered {
            requests.notify(Cue::Order);
        }
        if self.selected != selection.selected {
            if !jump && !ordered && !selection.selected.is_empty() {
                requests.notify(Cue::Select);
            }
            self.selected.clone_from(&selection.selected);
        }
        let alarm = news.alarm().is_some();
        let mut fighting = !jump && alarm && !self.alarm;
        self.alarm = alarm;
        if fighting {
            requests.notify(Cue::Alarm);
        }
        if !jump {
            for event in events {
                if let Some(source) = listener.source(event.position) {
                    requests.offer(event.cue, source);
                    if event.cue != Cue::Collapse {
                        fighting = true;
                    }
                }
            }
        }
        if !new_tick && !jump {
            return fighting;
        }
        if let Some(player) = now.players.iter().find(|p| p.id == me) {
            let count = player.researched_techs.len();
            if !jump {
                if let Some((age, techs)) = &self.progress {
                    if *age != player.current_age {
                        requests.notify(Cue::Age);
                    } else if count > *techs {
                        requests.notify(Cue::Research);
                    }
                }
            }
            self.progress = Some((player.current_age.clone(), count));
        }
        let Some(before) = session.previous.as_ref().filter(|_| !jump) else {
            return fighting;
        };
        // Both snapshots are sorted. Merge once per new tick instead of a
        // search for every footstep or keeping our own copy of the world.
        let mut old = before.entities.iter().peekable();
        for entity in &now.entities {
            let [x, _, z] = entity.position;
            if entity.inside.is_some() {
                continue;
            }
            let Some(source) = listener.source(grid_to_screen(x, z)) else {
                continue;
            };
            if !fog.map_or(entity.owner == Some(me), |fog| {
                fog.shows(me, entity.owner, x, z)
            }) {
                continue;
            }
            let unit = match entity.entity_type {
                EntityType::Building(kind) => {
                    if entity.construction.is_none() && entity.assimilating.is_none() {
                        match kind {
                            BuildingType::Market => requests.offer(Cue::Market, source),
                            BuildingType::Smelter => requests.offer(Cue::Forge, source),
                            BuildingType::Dockyard => requests.offer(Cue::Harbor, source),
                            _ => {}
                        }
                    }
                    continue;
                }
                EntityType::Unit(unit) => unit,
                _ => continue,
            };
            if entity
                .citizen
                .as_ref()
                .is_some_and(|c| c.activity == CitizenActivity::Building)
            {
                requests.offer(Cue::Build, source);
            }
            while old.peek().is_some_and(|e| e.id < entity.id) {
                old.next();
            }
            let Some(prior) = old
                .peek()
                .filter(|e| e.id == entity.id && e.inside.is_none())
            else {
                continue;
            };
            if let Some(combat) = entity.combat {
                if combat.in_range
                    && combat.strikes > prior.combat.map_or(0, |c| c.strikes)
                    && info
                        .unit_def_of(entity.owner, unit)
                        .is_some_and(|u| !u.is_ranged())
                {
                    requests.offer(strike(unit, info.tier_of(entity.owner, unit)), source);
                    fighting = true;
                }
            }
            let travel = Vec2::new(x - prior.position[0], z - prior.position[2]).length_squared();
            if !(0.000001..1.0).contains(&travel) || !info.map().is_land(x, z) {
                continue;
            }
            if let Some(cue) = step(unit, info.tier_of(entity.owner, unit)) {
                requests.offer(cue, source);
            }
        }
        fighting
    }
}

// Tanks resolve strikes at contact range even though they fire a gun.
fn strike(unit: UnitType, tier: u8) -> Cue {
    if unit == UnitType::Cavalry && tier >= 4 {
        Cue::Cannon
    } else {
        Cue::Clash
    }
}

fn step(unit: UnitType, tier: u8) -> Option<Cue> {
    use UnitType::*;
    match unit {
        Cavalry | MountedArcher if tier < 4 => Some(Cue::Hoof),
        Citizen | Infantry | Scout | Archer | Scholar | Merchant => Some(Cue::Step),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanks_fire_while_horses_and_bayonets_clash() {
        assert_eq!(strike(UnitType::Cavalry, 4), Cue::Cannon);
        assert_eq!(strike(UnitType::Cavalry, 3), Cue::Clash);
        assert_eq!(strike(UnitType::Infantry, 4), Cue::Clash);
    }

    #[test]
    fn camera_centers_pans_and_fades_to_silence() {
        let mut listener = Listener {
            center: Vec2::new(-44., 12.),
            half: Vec2::new(400., 260.),
            zoom: 1.,
        };
        let center = listener.center;
        let near = listener.source(center).unwrap();
        assert_eq!(near.pan, 0.);
        let side = listener.source(center + Vec2::X * 320.).unwrap();
        let other = listener.source(center - Vec2::X * 320.).unwrap();
        assert!(side.volume < near.volume && side.pan > 0. && other.pan == -side.pan);
        assert!(listener.source(center + Vec2::Y * 260.).is_none());
        assert!(listener.source(center - Vec2::X * 401.).is_none());
        listener.zoom = 3.;
        assert!(listener.source(center).unwrap().volume < near.volume * 0.4);
    }

    #[test]
    fn a_tank_or_ship_never_clops() {
        assert_eq!(step(UnitType::Cavalry, 3), Some(Cue::Hoof));
        assert_eq!(step(UnitType::Cavalry, 4), None);
        assert_eq!(step(UnitType::MountedArcher, 4), None);
        assert_eq!(step(UnitType::HeavyWarship, 1), None);
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use shared::{AiDifficulty, SkirmishSetup};

    #[test]
    fn fog_and_loads_are_quiet_but_local_research_and_orders_are_audible_once() {
        let mut session = SimSession::default();
        session.start_skirmish(20, 101, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
        let mut scene = Scene::default();
        let mut selection = SelectionState::default();
        let news = BattleNews::default();
        let me = selection.active_player;
        let fog = FogOfWar::new(8, default(), default());
        let mut world = session.current.clone().unwrap();
        let mut market = world.entities[0].clone();
        market.entity_type = EntityType::Building(BuildingType::Market);
        market.owner = Some(PlayerId(2));
        market.position = [0.; 3];
        market.construction = None;
        world.entities = vec![market];
        let mut sample = |s: &SimSession, select: &SelectionState| {
            let mut requests = Requests::default();
            let listener = Listener {
                center: Vec2::ZERO,
                half: Vec2::splat(250.),
                zoom: 1.0,
            };
            let battle = scene.collect(
                s,
                select,
                &news,
                Some(&fog),
                listener,
                std::iter::empty(),
                &mut requests,
            );
            assert!(!battle);
            requests.best
        };
        session.show(world.clone(), true);
        assert!(sample(&session, &selection).is_empty());
        world.tick += 1;
        session.show(world.clone(), false);
        assert!(
            sample(&session, &selection).is_empty(),
            "unseen enemy market"
        );
        world.tick += 1;
        world.entities[0].owner = Some(me);
        world
            .players
            .iter_mut()
            .find(|p| p.id == me)
            .unwrap()
            .researched_techs
            .push("writing".into());
        session.show(world.clone(), false);
        let requests = sample(&session, &selection);
        assert!(requests.contains_key(&Cue::Research));
        assert!(requests.contains_key(&Cue::Market));
        assert!(sample(&session, &selection).is_empty());
        selection.select(vec![world.entities[0].id]);
        assert!(sample(&session, &selection).contains_key(&Cue::Select));
        session.feedback.issued(
            &shared::GameCommand::Stop {
                entities: selection.selected.clone(),
            },
            Some(&world),
        );
        assert!(sample(&session, &selection).contains_key(&Cue::Order));
        assert!(sample(&session, &selection).is_empty());
        world.tick += 1;
        let player = world.players.iter_mut().find(|p| p.id == me).unwrap();
        player.current_age = AgeId("classical_age".into());
        player.researched_techs.push("new age".into());
        session.show(world.clone(), false);
        let requests = sample(&session, &selection);
        assert!(requests.contains_key(&Cue::Age));
        assert!(!requests.contains_key(&Cue::Research));
        world.tick += 1;
        world
            .players
            .iter_mut()
            .find(|p| p.id == me)
            .unwrap()
            .current_age = AgeId("medieval_age".into());
        session.show(world, true);
        assert!(sample(&session, &selection).is_empty(), "correction");
    }
}
