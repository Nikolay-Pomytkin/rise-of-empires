//! Sound follows the viewed player. Only the player's own alerts and UI
//! acknowledgements are global. Never infer a target's location from a shot.
use bevy::prelude::*;
use shared::{
    AgeId, BuildingType, CitizenActivity, EntityId, EntityType, PlayerId, PlayerStatus, UnitType,
    WorldSnapshot,
};

use super::{Cue, Requests, Source, WorldSound};
use crate::crops::{keeps_pigs, FarmStage, FarmStages};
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

/// Seconds of a countdown to a win by land that are struck: each of the last
/// ten, and two before to say it is getting near.
fn struck(left: u64) -> bool {
    matches!(left, 1..=10 | 30 | 60)
}

impl Listener {
    pub(super) fn source(&self, position: Vec2) -> Option<Source> {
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
    deals: u64,
    refusals: u64,
    progress: Option<(AgeId, usize)>,
    alarm: bool,
    /// Whole seconds left of a countdown to a win by land.
    countdown: Option<u64>,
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
        stages: Option<&FarmStages>,
        listener: &Listener,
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
        let feedback = &session.feedback;
        let ordered = self.orders != feedback.orders;
        let dealt = self.deals != feedback.deals;
        let refused = self.refusals != feedback.refusals;
        (self.orders, self.deals, self.refusals) =
            (feedback.orders, feedback.deals, feedback.refusals);
        if !jump && (ordered || refused) {
            // One answer to one click.
            requests.notify(match (refused, dealt) {
                (true, _) => Cue::Refused,
                (_, true) => Cue::Deal,
                _ => Cue::Order,
            });
        }
        if self.selected != selection.selected {
            if !jump && !ordered && !refused && !selection.selected.is_empty() {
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
        let countdown = countdown(now, session.tick_rate);
        if !jump && countdown != self.countdown && countdown.is_some_and(struck) {
            requests.notify(Cue::Tick);
        }
        self.countdown = countdown;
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
                        if let Some(cue) = workshop(kind, info.era_of(entity.owner)) {
                            requests.offer(cue, source);
                        }
                    }
                    continue;
                }
                EntityType::Unit(unit) => unit,
                _ => continue,
            };
            if let Some(citizen) = &entity.citizen {
                let cue = match citizen.activity {
                    CitizenActivity::Building => Some(Cue::Build),
                    CitizenActivity::Working => citizen.building.and_then(|site| {
                        let i = now.entities.binary_search_by_key(&site, |e| e.id).ok()?;
                        let EntityType::Building(kind) = now.entities[i].entity_type else {
                            return None;
                        };
                        labour(
                            kind,
                            stages.and_then(|s| s.0.get(&site).copied()),
                            keeps_pigs(session.seed, site),
                        )
                    }),
                    _ => None,
                };
                if let Some(cue) = cue {
                    requests.offer(cue, source);
                }
            }
            if entity.fishing.is_some_and(|fishing| fishing.casting) {
                requests.offer(Cue::Nets, source);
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
            // A caravan turns round where it is paid.
            let turned = |then: shared::TradeState| {
                entity
                    .trade
                    .is_some_and(|trade| trade.heading_away != then.heading_away)
            };
            if entity.owner == Some(me) && prior.trade.is_some_and(turned) {
                requests.offer(Cue::Coins, source);
            }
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
            if !(0.000001..1.0).contains(&travel) {
                continue;
            }
            let afloat = !info.map().is_land(x, z);
            requests.offer(
                passing(unit, info.look_era(entity.owner, unit), afloat),
                source,
            );
        }
        fighting
    }
}

/// The countdown everyone sees, in whole seconds left.
fn countdown(world: &WorldSnapshot, tick_rate: u32) -> Option<u64> {
    world
        .players
        .iter()
        .filter(|p| p.status == PlayerStatus::Playing)
        .find_map(|p| p.wins_at)
        .map(|tick| {
            tick.saturating_sub(world.tick)
                .div_ceil(u64::from(tick_rate.max(1)))
        })
}

/// A finished building going about its business. Steam and steel change the
/// smelter and the sawmill, as they do their pictures.
fn workshop(kind: BuildingType, era: u8) -> Option<Cue> {
    Some(match kind {
        BuildingType::Market => Cue::Market,
        BuildingType::Smelter if era >= 3 => Cue::Factory,
        BuildingType::Smelter => Cue::Forge,
        BuildingType::LumberMill if era >= 3 => Cue::Saw,
        BuildingType::LumberMill => Cue::Mill,
        BuildingType::Dockyard => Cue::Harbor,
        BuildingType::Refinery => Cue::Refinery,
        // It keeps tanks in the last era, and no horses.
        BuildingType::Stable if era < 4 => Cue::Stable,
        _ => return None,
    })
}

/// A citizen at work, as they are drawn: farmers mow only a ripe field, and
/// some farms keep pigs.
fn labour(kind: BuildingType, field: Option<FarmStage>, pigs: bool) -> Option<Cue> {
    match kind {
        BuildingType::LumberCamp => Some(Cue::Chop),
        BuildingType::Mine => Some(Cue::Pick),
        BuildingType::OilWell => Some(Cue::Pump),
        BuildingType::Farm if pigs => Some(Cue::Pigs),
        BuildingType::Farm if field == Some(FarmStage::Ripe) => Some(Cue::Reap),
        _ => None,
    }
}

/// A blow struck hand to hand. A tank resolves its strikes at contact range
/// even though it fires a gun.
fn strike(unit: UnitType, tier: u8) -> Cue {
    match (unit, tier) {
        (UnitType::Cavalry, 4..) => Cue::Tank,
        (UnitType::Infantry, 3..) => Cue::Bayonet,
        (UnitType::Citizen, _) | (_, ..=1) => Cue::Spear,
        _ => Cue::Clash,
    }
}

/// What a unit on the move sounds like, drawn as in `era`.
fn passing(unit: UnitType, era: u8, afloat: bool) -> Cue {
    use UnitType::*;
    match unit {
        FishingBoat | Warship | HeavyWarship if era >= 3 => Cue::Steamer,
        // Soldiers and citizens cross water in rowing boats in any age.
        _ if afloat => Cue::Oars,
        FishingBoat | Warship | HeavyWarship => Cue::Oars,
        Cavalry | MountedArcher | Catapult | Trebuchet | Caravan if era >= 4 => Cue::Engine,
        Cavalry | MountedArcher => Cue::Hoof,
        Catapult | Trebuchet | Caravan => Cue::Wheels,
        Squadron => Cue::Engine,
        Citizen | Infantry | Scout | Archer | Scholar | Merchant => Cue::Step,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_era_fights_with_its_own_arms() {
        use UnitType::*;
        // Bronze and ash, then steel, then the bayonet; and horses, until
        // they are tanks.
        assert_eq!(
            [1, 2, 3, 4].map(|tier| strike(Infantry, tier)),
            [Cue::Spear, Cue::Clash, Cue::Bayonet, Cue::Bayonet]
        );
        assert_eq!(
            [1, 2, 3, 4].map(|tier| strike(Cavalry, tier)),
            [Cue::Spear, Cue::Clash, Cue::Clash, Cue::Tank]
        );
        assert_eq!(strike(Citizen, 1), Cue::Spear);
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
        use UnitType::*;
        assert_eq!(passing(Cavalry, 3, false), Cue::Hoof);
        assert_eq!(passing(Cavalry, 4, false), Cue::Engine);
        assert_eq!(passing(MountedArcher, 4, false), Cue::Engine);
        assert_eq!(passing(Caravan, 3, false), Cue::Wheels);
        assert_eq!(passing(HeavyWarship, 1, true), Cue::Oars);
        assert_eq!(passing(HeavyWarship, 3, true), Cue::Steamer);
        assert_eq!(passing(Infantry, 4, true), Cue::Oars);
    }

    #[test]
    fn work_sounds_like_its_picture() {
        use BuildingType::*;
        assert_eq!(labour(LumberCamp, None, false), Some(Cue::Chop));
        assert_eq!(labour(Mine, None, false), Some(Cue::Pick));
        assert_eq!(labour(OilWell, None, false), Some(Cue::Pump));
        // Sowing makes no sound worth hearing, and a pen has pigs all year.
        assert_eq!(labour(Farm, Some(FarmStage::Growing), false), None);
        assert_eq!(labour(Farm, Some(FarmStage::Ripe), false), Some(Cue::Reap));
        assert_eq!(labour(Farm, Some(FarmStage::Tilled), true), Some(Cue::Pigs));
        assert_eq!(
            [1, 2, 3, 4].map(|era| workshop(LumberMill, era)),
            [
                Some(Cue::Mill),
                Some(Cue::Mill),
                Some(Cue::Saw),
                Some(Cue::Saw)
            ]
        );
        assert_eq!(workshop(Smelter, 2), Some(Cue::Forge));
        assert_eq!(workshop(Smelter, 3), Some(Cue::Factory));
        assert_eq!(workshop(Stable, 4), None);
        assert_eq!(workshop(Library, 1), None);
    }

    #[test]
    fn the_last_ten_seconds_of_a_countdown_are_struck() {
        let counts: Vec<u64> = (0..=180).rev().filter(|&left| struck(left)).collect();
        assert_eq!(counts, [60, 30, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]);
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
                None,
                &listener,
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
