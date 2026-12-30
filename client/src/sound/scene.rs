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
    pub(super) company: Option<&'static super::replies::Company>,
    selected: Vec<EntityId>,
    orders: u64,
    attack_orders: u64,
    deals: u64,
    refusals: u64,
    progress: Option<(AgeId, usize)>,
    /// The alarm that is up, if one is: whether it is of an air raid. Soldiers
    /// who come right behind the aircraft are news of their own.
    alarm: Option<bool>,
    /// Whole seconds left of a countdown to a win by land.
    countdown: Option<u64>,
}

impl Scene {
    pub(super) fn last_viewed(&self) -> bool {
        self.last.is_some()
    }

    pub(super) fn same_view(&self, session: &SimSession, me: PlayerId) -> bool {
        let jumps = session.watching.as_ref().map_or(0, |play| play.jumps);
        self.last.is_some_and(|(seed, player, seek, _)| {
            (seed, player, seek) == (session.seed, me, jumps)
        })
    }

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
        self.company = super::replies::Company::local(session, me);
        let continuing = self.same_view(session, me)
            && self.last.is_some_and(|(_, _, _, tick)| {
                now.tick >= tick && now.tick - tick <= u64::from(session.tick_rate)
            });
        let new_tick = self.last.is_none_or(|p| p.3 != now.tick);
        let jumps = session.watching.as_ref().map_or(0, |play| play.jumps);
        self.last = Some((session.seed, me, jumps, now.tick));
        let jump = !continuing
            || new_tick
                && session
                    .previous
                    .as_ref()
                    .is_some_and(|p| p.tick == now.tick);
        let feedback = &session.feedback;
        let ordered = self.orders != feedback.orders;
        let attacked = self.attack_orders != feedback.attack_orders;
        self.attack_orders = feedback.attack_orders;
        let dealt = self.deals != feedback.deals;
        let refused = self.refusals != feedback.refusals;
        (self.orders, self.deals, self.refusals) =
            (feedback.orders, feedback.deals, feedback.refusals);
        if !jump && (ordered || refused) {
            // One answer to one click.
            requests.notify(match (refused, dealt) {
                (true, _) => Cue::Refused,
                (_, true) => Cue::Deal,
                _ if attacked => Cue::AttackOrder,
                _ => Cue::Order,
            });
            if !refused && !dealt && self.company.is_some() {
                if let Some((unit, cue)) = feedback.reply {
                    requests.reply(now, me, unit, cue);
                }
            }
        }
        if self.selected != selection.selected {
            if !jump && !ordered && !refused && !selection.selected.is_empty() {
                requests.notify(Cue::Select);
                let first = selection.selected[0];
                if self.company.is_some() && !self.selected.contains(&first) {
                    requests.reply(now, me, first, Cue::Ready);
                }
            }
            self.selected.clone_from(&selection.selected);
        }
        let alarm = news.alarm().map(|_| news.raided());
        let mut fighting = !jump && alarm.is_some() && alarm != self.alarm;
        self.alarm = alarm;
        // An air raid has a siren of its own (`watch_the_war`).
        if fighting && !news.raided() {
            requests.notify(Cue::Alarm);
        }
        if !jump {
            for event in events {
                if let Some(source) = listener.source(event.position) {
                    requests.offer(event.cue, source);
                    // In the early eras a single volley mustn't count
                    // twice toward a skirmish when its stone lands.
                    fighting |= match event.cue {
                        Cue::Collapse | Cue::Chop | Cue::DoubleChop | Cue::Build | Cue::Pick => {
                            false
                        }
                        Cue::Hit
                        | Cue::StoneHit
                        | Cue::Splash
                        | Cue::Bullet
                        | Cue::Blast
                        | Cue::Airburst
                        | Cue::Bomb => info.era_of(Some(me)) >= 3,
                        _ => true,
                    };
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
            let shown = || {
                fog.map_or(entity.owner == Some(me), |fog| {
                    fog.shows(me, entity.owner, x, z)
                })
            };
            if let Some(air) = entity.air.filter(|air| air.phase.airborne()) {
                let speed = info
                    .unit_def_of(entity.owner, UnitType::Squadron)
                    .map_or(0.0, |def| def.speed);
                let then = before.entities.binary_search_by_key(&entity.id, |e| e.id);
                let then = then.ok().and_then(|i| before.entities[i].air);
                let turns = then.is_some_and(|then| then.heading != air.heading);
                let (at, level) = overhead(Vec2::new(x, z), air.heading.into(), speed, turns);
                let source = listener.source(grid_to_screen(at.x, at.y));
                if let Some(source) = source.filter(|_| shown()) {
                    let era = info.look_era(entity.owner, UnitType::Squadron);
                    let volume = source.volume * level;
                    requests.offer(
                        passing(UnitType::Squadron, era, false),
                        Source { volume, ..source },
                    );
                }
                continue;
            }
            let Some(source) = listener.source(grid_to_screen(x, z)) else {
                continue;
            };
            if !shown() {
                continue;
            }
            let unit = match entity.entity_type {
                EntityType::Building(kind) => {
                    if entity.construction.is_none() && entity.assimilating.is_none() {
                        let cue = workshop(kind, info.era_of(entity.owner));
                        // An airfield is heard while there is anyone at home.
                        let home = || {
                            let mut flights = now.entities.iter().filter_map(|e| e.air);
                            flights.any(|a| a.base == Some(entity.id) && !a.phase.airborne())
                        };
                        if let Some(cue) = cue.filter(|&cue| cue != Cue::Airfield || home()) {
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
                    // The hammer, pick and early axe are offered on contact
                    // by presentation::worksite. A sawyer never hammers.
                    CitizenActivity::Working => citizen.building.and_then(|site| {
                        let i = now.entities.binary_search_by_key(&site, |e| e.id).ok()?;
                        let EntityType::Building(kind) = now.entities[i].entity_type else {
                            return None;
                        };
                        // The later saws still use the workshop rhythm.
                        if kind == BuildingType::LumberCamp && info.era_of(entity.owner) < 3 {
                            return None;
                        }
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

/// Seconds after it begins that the sound of aircraft going over is at its
/// height (`biplanes` and `jets` in `tools/audio/aircraft.py`).
const OVERHEAD: f32 = 1.8;
/// How loud one is that circles, beside one that goes over. It may go on for
/// as long as the player likes.
const CIRCLING: f32 = 0.45;

/// Where a squadron is to be heard from that is `at` this place, flying this
/// way and this fast, and how loud: where it is about to be, so that it is
/// heard coming and is loudest as it passes. One that `turns` is going
/// round, and stays about where it is.
fn overhead(at: Vec2, heading: Vec2, speed: f32, turns: bool) -> (Vec2, f32) {
    if turns {
        (at, CIRCLING)
    } else {
        (at + heading * speed * OVERHEAD, 1.0)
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
        BuildingType::Airfield => Cue::Airfield,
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
        BuildingType::OilWell => Some(Cue::Pump),
        BuildingType::Farm if pigs => Some(Cue::Pigs),
        BuildingType::Farm if field == Some(FarmStage::Ripe) => Some(Cue::Reap),
        _ => None,
    }
}

/// A blow struck hand to hand. Tank fire is heard when its shell launches.
fn strike(unit: UnitType, tier: u8) -> Cue {
    match (unit, tier) {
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
        Squadron if era >= 4 => Cue::Jets,
        Squadron => Cue::Biplanes,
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
            [1, 2, 3].map(|tier| strike(Cavalry, tier)),
            [Cue::Spear, Cue::Clash, Cue::Clash]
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
    fn aircraft_are_heard_coming_and_a_circling_one_where_it_is() {
        use UnitType::Squadron;
        assert_eq!(passing(Squadron, 3, false), Cue::Biplanes);
        assert_eq!(passing(Squadron, 4, false), Cue::Jets);
        let at = Vec2::new(10., 4.);
        // Loudest as it goes over, which is where it will be by then.
        let (ahead, level) = overhead(at, Vec2::Y, 9., false);
        assert!(ahead.distance(at + Vec2::Y * 9. * OVERHEAD) < 1e-3 && level == 1.);
        // Going round it never gets there, and it may go on for hours.
        let (there, level) = overhead(at, Vec2::Y, 9., true);
        assert!(there == at && level < 0.6);
        assert_eq!(workshop(BuildingType::Airfield, 3), Some(Cue::Airfield));
    }

    #[test]
    fn work_sounds_like_its_picture() {
        use BuildingType::*;
        assert_eq!(labour(LumberCamp, None, false), Some(Cue::Chop));
        assert_eq!(labour(Mine, None, false), None);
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
        use shared::{GameCommand, UnitOrder};
        let units = || selection.selected.clone();
        for order in [
            GameCommand::Attack {
                entities: units(),
                target: EntityId(7),
            },
            GameCommand::AttackMove {
                entities: units(),
                target_x: 5.,
                target_z: 7.,
            },
            GameCommand::Queue {
                units: units(),
                order: UnitOrder::Attack(EntityId(7)),
            },
            GameCommand::Queue {
                units: units(),
                order: UnitOrder::AttackMove { x: 5., z: 7. },
            },
        ] {
            session.feedback.issued(&order, Some(&world));
            let requests = sample(&session, &selection);
            assert!(requests.contains_key(&Cue::AttackOrder));
            assert!(!requests.contains_key(&Cue::Order));
            assert!(sample(&session, &selection).is_empty());
        }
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

    #[test]
    fn an_airfield_is_heard_while_someone_is_home_and_aircraft_where_they_are_seen() {
        use crate::input::sorties::tests::{airfield, squadron};
        use shared::AirPhase::{Covering, Ready};
        let mut session = SimSession::default();
        session.start_skirmish(20, 101, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
        let mut world = session.current.clone().unwrap();
        let mut scene = Scene::default();
        let fog = FogOfWar::new(64, default(), default());
        let mut heard = |entities: Vec<shared::EntitySnapshot>| {
            world.tick += 1;
            world.entities = entities;
            session.show(world.clone(), false);
            let mut requests = Requests::default();
            let listener = Listener {
                center: Vec2::ZERO,
                half: Vec2::splat(900.),
                zoom: 1.0,
            };
            scene.collect(
                &session,
                &SelectionState::default(),
                &BattleNews::default(),
                Some(&fog),
                None,
                &listener,
                std::iter::empty(),
                &mut requests,
            );
            let mut cues: Vec<Cue> = requests.best.into_keys().collect();
            cues.sort_by_key(|&cue| cue as u8);
            cues
        };
        let base = || airfield(1, 0.);
        assert_eq!(heard(vec![base()]), []);
        assert_eq!(heard(vec![base()]), [], "nobody is home");
        assert_eq!(heard(vec![base(), squadron(2, 1, Ready)]), [Cue::Airfield]);
        // Off it goes: what is heard is that.
        let mut away = squadron(2, 1, Covering);
        away.position = [6., 0., 0.];
        assert_eq!(heard(vec![base(), away.clone()]), [Cue::Biplanes]);
        // A rival's, over land that the player doesn't see.
        away.owner = Some(PlayerId(2));
        assert_eq!(heard(vec![base(), away]), []);
    }

    #[test]
    fn one_volley_has_two_sounds_but_one_strike_toward_a_skirmish() {
        let mut session = SimSession::default();
        session.start_skirmish(20, 101, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
        let mut scene = Scene::default();
        let mut strike = |cue| {
            let mut requests = Requests::default();
            let shot = WorldSound {
                cue,
                position: Vec2::ZERO,
            };
            let fighting = scene.collect(
                &session,
                &SelectionState::default(),
                &BattleNews::default(),
                None,
                None,
                &Listener {
                    center: Vec2::ZERO,
                    half: Vec2::splat(250.),
                    zoom: 1.0,
                },
                std::iter::once(&shot),
                &mut requests,
            );
            (fighting, requests.best.contains_key(&cue))
        };
        assert_eq!(strike(Cue::Siege), (false, false), "first snapshot");
        assert_eq!(strike(Cue::Siege), (true, true));
        assert_eq!(strike(Cue::StoneHit), (false, true));
        assert_eq!(strike(Cue::Chop), (false, true));
        assert_eq!(strike(Cue::DoubleChop), (false, true));
        assert_eq!(strike(Cue::Pick), (false, true));
        assert_eq!(strike(Cue::Build), (false, true));
        assert_eq!(strike(Cue::Bow), (true, true));
        assert_eq!(strike(Cue::Hit), (false, true));
    }

    #[test]
    fn the_alarm_is_for_a_battle_and_an_air_raid_has_its_siren() {
        for raid in [false, true] {
            let mut session = SimSession::default();
            session.start_skirmish(20, 101, &SkirmishSetup::against_ai(1, AiDifficulty::Easy));
            let mut world = session.current.clone().unwrap();
            let mut scene = Scene::default();
            let mut heard = |session: &SimSession, news: &BattleNews| {
                let mut requests = Requests::default();
                let listener = Listener {
                    center: Vec2::ZERO,
                    half: Vec2::splat(250.),
                    zoom: 1.0,
                };
                // Music for a fight, either way.
                let battle = scene.collect(
                    session,
                    &SelectionState::default(),
                    news,
                    None,
                    None,
                    &listener,
                    std::iter::empty(),
                    &mut requests,
                );
                (battle, requests.best.contains_key(&Cue::Alarm))
            };
            let mut news = BattleNews::default();
            assert_eq!(heard(&session, &news), (false, false));
            world.tick += 1;
            session.show(world, false);
            news.alarm_at(vec![Vec2::ZERO], raid);
            assert_eq!(heard(&session, &news), (true, !raid));
            assert_eq!(heard(&session, &news), (false, false), "once");
            // Soldiers come while the word of the raid is still up.
            news.alarm_at(vec![Vec2::ZERO], false);
            assert_eq!(heard(&session, &news), (raid, raid));
        }
    }
}
