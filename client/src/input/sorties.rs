//! Ordering aircraft. A squadron takes no orders: its base does. So the
//! selection speaks for the air bases in it, and for the bases of any
//! squadrons in it, and an armed raid or cover is judged here, for the ring,
//! the pointer and the click alike, by the rules the sim goes by.

use bevy::prelude::*;
use shared::{
    AirPhase, AirState, BuildingType, EntityId, EntitySnapshot, EntityType, GameCommand, PlayerId,
    RaidMark, RaidThing, UnitType, WorldSnapshot,
};

use super::{enemy_of, lookup, Armed, SelectionState};
use crate::fog::{FogOfWar, Knowledge};
use crate::keys::{Action, Keys};
use crate::session::{MatchInfo, SimSession};

/// Whether `entity` is an air base squadrons can fly from now.
fn open_base(entity: &EntitySnapshot, player: PlayerId) -> bool {
    entity.owner == Some(player) && entity.air_base.is_some() && entity.assimilating.is_none()
}

/// The air bases `selected` speaks for: each of `player`'s own in it, and
/// the base of each of their squadrons in it, once.
pub(crate) fn bases_of(
    snapshot: &WorldSnapshot,
    selected: &[EntityId],
    player: PlayerId,
) -> Vec<EntityId> {
    let mut bases = Vec::new();
    for entity in selected.iter().filter_map(|id| lookup(snapshot, *id)) {
        let base = match entity.air {
            Some(air) if entity.owner == Some(player) => {
                air.base.and_then(|base| lookup(snapshot, base))
            }
            _ => Some(entity),
        };
        if let Some(base) = base.filter(|base| open_base(base, player)) {
            if !bases.contains(&base.id) {
                bases.push(base.id);
            }
        }
    }
    bases
}

/// [`bases_of`] the current selection.
pub(crate) fn bases_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    session.current.as_ref().map_or_else(Vec::new, |snapshot| {
        bases_of(snapshot, &selection.selected, selection.active_player)
    })
}

/// `selected`, and those of `bases` that aren't in it: whom Stop is for.
pub(super) fn and_bases(selected: &[EntityId], bases: &[EntityId]) -> Vec<EntityId> {
    let more = bases.iter().filter(|base| !selected.contains(base));
    selected.iter().chain(more).copied().collect()
}

/// An air base and the squadrons that call it home.
#[derive(Clone, Debug)]
pub(crate) struct Wing {
    pub at: Vec2,
    /// How many squadrons it has room for.
    pub room: u32,
    /// The place it keeps covered.
    pub cover: Option<Vec2>,
    /// Each squadron, in id order, with the share of its hit points left.
    pub squadrons: Vec<(AirState, f32)>,
}

impl Wing {
    pub fn ready(&self) -> usize {
        self.squadrons
            .iter()
            .filter(|(air, _)| air.phase == AirPhase::Ready)
            .count()
    }
}

/// The wing at each of `bases`.
pub(crate) fn wings(snapshot: &WorldSnapshot, bases: &[EntityId]) -> Vec<Wing> {
    bases
        .iter()
        .filter_map(|id| {
            let base = lookup(snapshot, *id)?;
            let state = base.air_base?;
            Some(Wing {
                at: Vec2::new(base.position[0], base.position[2]),
                room: state.squadrons,
                cover: state.cover.map(Vec2::from),
                squadrons: snapshot
                    .entities
                    .iter()
                    .filter_map(|e| {
                        let air = e.air.filter(|air| air.base == Some(*id))?;
                        let (hp, max) = e.health.unwrap_or((1, 1));
                        Some((air, hp as f32 / max.max(1) as f32))
                    })
                    .collect(),
            })
        })
        .collect()
}

/// What an armed order would do where the pointer is.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Aim {
    /// Where it would go: the pointer, on the grid.
    pub at: Vec2,
    /// Whether the pointer is on the map, and not on a panel.
    pub over_map: bool,
    /// How far each selected base's squadrons reach: where it is, and tiles.
    pub reach: Vec<(Vec2, f32)>,
    /// What a raid would bomb, as far as the player can see: where it is, and
    /// half its side.
    pub target: Option<(Vec2, f32)>,
    /// Beside the pointer.
    pub label: String,
    /// Why nothing would come of it.
    pub problem: Option<&'static str>,
}

/// What `armed` would do for `bases` where the pointer is: over an enemy, at
/// that enemy's middle, since a building stands taller than the ground it
/// hides. Off the map (`pointer` is None) only how far they reach.
pub(super) fn aimed(
    armed: Armed,
    session: &SimSession,
    player: PlayerId,
    bases: &[EntityId],
    pointer: Option<(Option<EntityId>, Vec2)>,
    fog: Option<&FogOfWar>,
) -> Option<Aim> {
    let (info, snapshot) = (session.info.as_ref()?, session.current.as_ref()?);
    let world = (info, snapshot);
    let Some((under, ground)) = pointer else {
        return Some(Aim {
            reach: reach(world, player, bases),
            label: armed.label().to_owned(),
            ..Aim::default()
        });
    };
    let at = under
        .filter(|id| armed == Armed::Raid && enemy_of(Some(snapshot), *id, player))
        .and_then(|id| lookup(snapshot, id))
        .map_or(ground, |e| Vec2::new(e.position[0], e.position[2]));
    Some(aim(armed, world, player, bases, at, fog))
}

/// Each base, and how far its squadrons fly from it.
pub(crate) fn reach(
    (info, snapshot): (&MatchInfo, &WorldSnapshot),
    player: PlayerId,
    bases: &[EntityId],
) -> Vec<(Vec2, f32)> {
    let Some(flight) = info
        .unit_def_of(Some(player), UnitType::Squadron)
        .and_then(|def| def.flight)
    else {
        return Vec::new();
    };
    wings(snapshot, bases)
        .iter()
        .map(|wing| (wing.at, flight.reach))
        .collect()
}

/// What `armed` would do for `bases` at `at`.
pub(crate) fn aim(
    armed: Armed,
    (info, snapshot): (&MatchInfo, &WorldSnapshot),
    player: PlayerId,
    bases: &[EntityId],
    at: Vec2,
    fog: Option<&FogOfWar>,
) -> Aim {
    let mut aim = Aim {
        at,
        over_map: true,
        reach: reach((info, snapshot), player, bases),
        ..Aim::default()
    };
    let Some((def, flight)) = info
        .unit_def_of(Some(player), UnitType::Squadron)
        .and_then(|def| Some((def, def.flight?)))
    else {
        return aim;
    };
    let wings = wings(snapshot, bases);
    let near: Vec<&Wing> = wings
        .iter()
        .filter(|wing| wing.at.distance(at) <= flight.reach)
        .collect();
    let known = fog.map_or(Knowledge::InSight, |fog| fog.at(at.x, at.y));

    aim.problem = if !info.map().on_map(at.x, at.y) {
        Some("Outside the map")
    } else if wings.iter().all(|wing| wing.squadrons.is_empty()) {
        Some("No squadrons yet: train some here")
    } else if near.is_empty() {
        Some("Out of reach")
    } else {
        None
    };
    if armed == Armed::Cover {
        aim.label = aim.problem.unwrap_or("Cover this place").to_owned();
        return aim;
    }

    let oil = snapshot
        .players
        .iter()
        .find(|p| p.id == player)
        .map_or(0, |p| p.resources.oil);
    aim.problem = aim.problem.or_else(|| {
        if known == Knowledge::Unexplored {
            Some("You have never been there")
        } else if near.iter().all(|wing| wing.ready() == 0) {
            Some("No squadron is ready")
        } else if oil < flight.oil {
            Some("Not enough oil")
        } else {
            None
        }
    });
    if known == Knowledge::Unexplored {
        // Nor does the pointer say what is there.
        aim.label = aim.problem.unwrap_or_default().to_owned();
        return aim;
    }
    let shown = |e: &&EntitySnapshot| {
        e.owner
            .is_some_and(|owner| owner != player && !owner.is_neutral())
            && e.inside.is_none()
            && !e.airborne()
            && fog.is_none_or(|fog| fog.shows(player, e.owner, e.position[0], e.position[2]))
    };
    let thing = |e: &EntitySnapshot| RaidThing {
        id: e.id,
        kind: e.entity_type,
        x: e.position[0],
        z: e.position[2],
        footprint: match e.entity_type {
            EntityType::Building(kind) => info.building_def(kind).map_or(1, |def| def.footprint),
            _ => 0,
        },
        finished: e.construction.is_none(),
        health: e.health.unwrap_or((1, 1)),
    };
    let marks = |place: Vec2| {
        shared::raid_target(
            (place.x, place.y),
            snapshot
                .entities
                .iter()
                .filter(shown)
                .filter_map(|e| RaidMark::of(thing(e), |unit| def.percent_vs(unit))),
        )
    };
    match marks(at) {
        Some(mark) => {
            aim.target = Some((Vec2::new(mark.x, mark.z), mark.half));
            let name = lookup(snapshot, mark.id)
                .and_then(|e| info.name_of(e.entity_type, e.owner))
                .unwrap_or_default();
            aim.label = if mark.prime {
                format!("Raid: {name}")
            } else {
                format!("Raid: {name} (bombs do them little)")
            };
        }
        // They can't see what is there, so they are told only that.
        None if known != Knowledge::InSight => {
            aim.label = "Raid: out of sight, they will look".to_owned();
        }
        None => {
            // Say so if it is something bombs can do no more to.
            let spared = snapshot.entities.iter().filter(shown).find_map(|e| {
                let EntityType::Building(kind) = e.entity_type else {
                    return None;
                };
                let near = Vec2::new(e.position[0], e.position[2]).distance(at) <= 4.0;
                (near && e.construction.is_none()).then_some(kind)
            });
            aim.problem = aim.problem.or(Some(match spared {
                Some(BuildingType::TownCenter) => "Bombs can bring a city no lower: send soldiers",
                Some(kind) if kind.is_wonder() => "Completed wonders cannot be attacked",
                _ => "Nothing there to bomb",
            }));
        }
    }
    if let Some(problem) = aim.problem {
        aim.label = problem.to_owned();
    }
    aim
}

/// The order `armed` gives `bases` for `at`; a raid by one squadron with
/// `one`.
pub(crate) fn order(armed: Armed, bases: Vec<EntityId>, at: Vec2, one: bool) -> GameCommand {
    let (target_x, target_z) = (at.x, at.y);
    match armed {
        Armed::Cover => GameCommand::Cover {
            bases,
            target_x,
            target_z,
        },
        _ => GameCommand::Raid {
            bases,
            target_x,
            target_z,
            squadrons: one.then_some(1),
        },
    }
}

/// `command`, but if it is a raid, one by a single squadron: what Shift makes
/// of it, given with either button.
pub(crate) fn by_one(command: GameCommand) -> GameCommand {
    match command {
        GameCommand::Raid {
            bases,
            target_x,
            target_z,
            ..
        } => GameCommand::Raid {
            bases,
            target_x,
            target_z,
            squadrons: Some(1),
        },
        other => other,
    }
}

/// A right click on the minimap with only air bases selected: raid what is
/// there, by one squadron with `one`, or say why not. A raid or cover that is
/// still to be placed it puts away instead, as a right click on the map does.
/// Whether the click was theirs.
pub(crate) fn raid_from_afar(
    session: &mut SimSession,
    selection: &SelectionState,
    armed: &mut Option<Armed>,
    (at, one): (Vec2, bool),
    fog: Option<&FogOfWar>,
) -> bool {
    if armed.is_some_and(Armed::flies) {
        *armed = None;
        return true;
    }
    let me = selection.active_player;
    let bases = bases_selected(session, selection);
    let walks = !super::own_units_selected(session, selection).is_empty();
    if bases.is_empty() || walks || session.watching() {
        return false;
    }
    if let Some(aim) = aimed(Armed::Raid, session, me, &bases, Some((None, at)), fog) {
        session.feedback.explain(aim.problem);
        if aim.problem.is_none() {
            session.enqueue(order(Armed::Raid, bases, aim.at, one));
        }
    }
    true
}

/// The key just pressed that arms an order for air bases, if one was.
pub(super) fn armed_by(keys: &Keys, keyboard: &ButtonInput<KeyCode>) -> Option<Armed> {
    [(Action::Raid, Armed::Raid), (Action::Cover, Armed::Cover)]
        .into_iter()
        .find(|(action, _)| keys.just_pressed(*action, keyboard))
        .map(|(_, armed)| armed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::dev_capture::{scene_piece, scene_player};
    use shared::AirBaseState;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    /// A squadron of player 1's living at `base`.
    pub(crate) fn squadron(id: u64, base: u64, phase: AirPhase) -> EntitySnapshot {
        let mut e = scene_piece(
            EntityId(id),
            ME,
            EntityType::Unit(UnitType::Squadron),
            0.,
            0.,
        );
        e.health = Some((150, 150));
        e.air = Some(AirState {
            base: Some(EntityId(base)),
            phase,
            target: None,
            place: None,
            heading: [1., 0.],
            ticks_left: 0,
            laden: false,
        });
        if !phase.airborne() {
            e.inside = Some(EntityId(base));
        }
        e
    }

    pub(crate) fn airfield(id: u64, x: f32) -> EntitySnapshot {
        let mut e = scene_piece(
            EntityId(id),
            ME,
            EntityType::Building(BuildingType::Airfield),
            x,
            0.,
        );
        e.air_base = Some(AirBaseState {
            squadrons: 3,
            cover: None,
        });
        e
    }

    fn info() -> MatchInfo {
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..Default::default()
        };
        MatchInfo::new(1, &setup, Default::default())
    }

    /// An airfield with a squadron ready and one in the air, another field
    /// far off, and a rival's oil well and soldier.
    fn world() -> WorldSnapshot {
        let mut world = WorldSnapshot::new(10);
        let mut player = scene_player(ME, "industrial_age");
        player.resources.oil = 50;
        world.players = vec![player, scene_player(RIVAL, "industrial_age")];
        world.entities = vec![
            airfield(1, 0.),
            airfield(2, -200.),
            squadron(3, 1, AirPhase::Ready),
            squadron(4, 1, AirPhase::Raiding),
            scene_piece(
                EntityId(5),
                RIVAL,
                EntityType::Building(BuildingType::OilWell),
                80.,
                0.,
            ),
            scene_piece(
                EntityId(6),
                RIVAL,
                EntityType::Unit(UnitType::Infantry),
                70.,
                40.,
            ),
        ];
        world
    }

    fn at(world: &WorldSnapshot, armed: Armed, bases: &[u64], x: f32, z: f32) -> Aim {
        let bases: Vec<EntityId> = bases.iter().copied().map(EntityId).collect();
        aim(armed, (&info(), world), ME, &bases, Vec2::new(x, z), None)
    }

    #[test]
    fn a_selection_speaks_for_its_bases_and_its_squadrons_bases() {
        let mut world = world();
        let ids = |list: &[u64]| list.iter().copied().map(EntityId).collect::<Vec<_>>();
        assert_eq!(bases_of(&world, &ids(&[2, 1, 2]), ME), ids(&[2, 1]));
        // A squadron, in the air or not, stands for where it lives.
        assert_eq!(bases_of(&world, &ids(&[4, 3]), ME), ids(&[1]));
        // Not for a rival, nor what is no base, nor one still settling in.
        assert!(bases_of(&world, &ids(&[1, 4]), RIVAL).is_empty());
        assert!(bases_of(&world, &ids(&[5, 6]), ME).is_empty());
        world.entities[0].assimilating = Some(5);
        assert!(bases_of(&world, &ids(&[1, 4]), ME).is_empty());
    }

    #[test]
    fn a_raid_names_what_it_will_bomb_and_says_what_stops_it() {
        let mut world = world();
        let raid = |world: &WorldSnapshot, bases: &[u64], x, z| at(world, Armed::Raid, bases, x, z);
        let good = raid(&world, &[1], 77., 0.);
        assert_eq!(good.problem, None);
        assert_eq!(good.label, "Raid: Oil Well");
        assert_eq!(good.target, Some((Vec2::new(80., 0.), 1.5)));
        assert_eq!(good.reach, [(Vec2::ZERO, 90.)]);
        // A soldier only when there is nothing better, and with a warning.
        let foot = raid(&world, &[1], 70., 41.);
        assert!(
            foot.label.contains("bombs do them little"),
            "{}",
            foot.label
        );
        // Nothing there, nowhere it can reach, nobody to go, nothing to burn.
        let nothing = raid(&world, &[1], 50., 0.);
        assert_eq!(nothing.problem, Some("Nothing there to bomb"));
        assert_eq!(
            raid(&world, &[2], 77., 0.).problem,
            Some("No squadrons yet: train some here")
        );
        world.entities[3].air.as_mut().unwrap().base = Some(EntityId(2));
        assert_eq!(raid(&world, &[2], 77., 0.).problem, Some("Out of reach"));
        assert_eq!(raid(&world, &[1, 2], 77., 0.).problem, None);
        world.players[0].resources.oil = 9;
        assert_eq!(raid(&world, &[1], 77., 0.).problem, Some("Not enough oil"));
        world.players[0].resources.oil = 10;
        world.entities[2].air.as_mut().unwrap().phase = AirPhase::Rearming;
        assert_eq!(
            raid(&world, &[1], 77., 0.).problem,
            Some("No squadron is ready")
        );
    }

    #[test]
    fn a_city_at_its_lowest_is_left_to_soldiers() {
        let mut world = world();
        world.entities[4].entity_type = EntityType::Building(BuildingType::TownCenter);
        world.entities[4].health = Some((601, 2400));
        assert_eq!(at(&world, Armed::Raid, &[1], 80., 0.).problem, None);
        world.entities[4].health = Some((600, 2400));
        let low = at(&world, Armed::Raid, &[1], 80., 0.);
        assert_eq!(
            low.problem,
            Some("Bombs can bring a city no lower: send soldiers")
        );
        assert_eq!(low.target, None);
    }

    #[test]
    fn the_fog_keeps_its_secrets_from_the_pointer() {
        let world = world();
        let (info, bases) = (info(), [EntityId(1)]);
        let look = |fog: &FogOfWar, x: f32| {
            let place = Vec2::new(x, 0.);
            aim(Armed::Raid, (&info, &world), ME, &bases, place, Some(fog))
        };
        let mut fog = FogOfWar::new(256, default(), default());
        // Never been there.
        let dark = look(&fog, 77.);
        assert_eq!(dark.problem, Some("You have never been there"));
        assert_eq!((dark.target, dark.label.contains("Oil")), (None, false));
        // Been there once: it may be tried, but nothing is told, whether
        // there is something there or not.
        fog.restamp(&[(Vec2::new(77., 0.), 12.), (Vec2::new(50., 0.), 6.)]);
        fog.restamp(&[]);
        for x in [77., 50.] {
            let dim = look(&fog, x);
            assert_eq!((dim.problem, dim.target), (None, None), "{x}");
            assert!(dim.label.contains("out of sight"), "{}", dim.label);
        }
        // In sight.
        fog.restamp(&[(Vec2::new(77., 0.), 12.)]);
        assert_eq!(look(&fog, 77.).label, "Raid: Oil Well");
    }

    #[test]
    fn cover_needs_only_a_place_in_reach() {
        let mut world = world();
        world.players[0].resources.oil = 0;
        // Anywhere in reach, seen or not, whoever is ready.
        let good = at(&world, Armed::Cover, &[1], 60., 20.);
        assert_eq!((good.problem, good.target), (None, None));
        let far = at(&world, Armed::Cover, &[1], 95., 0.);
        assert_eq!(far.problem, Some("Out of reach"));
        assert_eq!(far.label, "Out of reach");
    }

    #[test]
    fn a_right_click_on_the_minimap_raids_or_puts_away_what_is_armed() {
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..Default::default()
        };
        let mut session = SimSession::default();
        session.start_remote(20, 1, &setup, ME);
        session.keyframe(world());
        let selection = SelectionState {
            selected: vec![EntityId(1)],
            ..Default::default()
        };
        let mut click = |armed: Option<Armed>, shift: bool| {
            let mut left = armed;
            let at = (Vec2::new(80., 0.), shift);
            assert!(raid_from_afar(
                &mut session,
                &selection,
                &mut left,
                at,
                None
            ));
            (left, std::mem::take(&mut session.outgoing))
        };
        for shift in [false, true] {
            let (_, sent) = click(None, shift);
            let [GameCommand::Raid { squadrons, .. }] = sent[..] else {
                panic!("no raid: {sent:?}");
            };
            assert_eq!(squadrons, shift.then_some(1));
        }
        // Not what they were about to say, and least of all the other.
        for armed in [Armed::Raid, Armed::Cover] {
            let (left, sent) = click(Some(armed), false);
            assert_eq!(left, None);
            assert!(sent.is_empty(), "{armed:?}: {sent:?}");
        }
    }

    #[test]
    fn each_order_goes_to_the_bases() {
        let bases = vec![EntityId(1), EntityId(2)];
        let place = Vec2::new(4., -5.);
        assert!(matches!(
            order(Armed::Raid, bases.clone(), place, false),
            GameCommand::Raid { bases: b, target_x, target_z, squadrons: None }
                if b == bases && (target_x, target_z) == (4., -5.)
        ));
        assert!(matches!(
            order(Armed::Raid, bases.clone(), place, true),
            GameCommand::Raid {
                squadrons: Some(1),
                ..
            }
        ));
        assert!(matches!(
            order(Armed::Cover, bases.clone(), place, true),
            GameCommand::Cover { bases: b, .. } if b == bases
        ));
    }
}
