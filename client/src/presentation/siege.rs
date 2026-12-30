//! A confirmed throw belongs to the engine, even if the victim is already
//! gone. The sheet carries the stone through frame 7. Frame 8 is empty.
use super::strikes::{Pose, View};
use bevy::prelude::{Entity, Vec2};
use shared::{CombatState, EntityId, EntitySnapshot, UnitType, WorldSnapshot};

pub(crate) const RELEASE: f32 = 8. / 32.;
pub(super) const FRAMES: usize = 24;
const LAST: usize = FRAMES - 1;

/// The stone centre at pose 8, measured from the three Blender rigs:
/// forward reach in tiles, projected height and radius in world pixels.
/// The pouch is still behind the axle while rising.
pub(crate) fn release(kind: UnitType, tier: u8) -> Option<(f32, f32, f32)> {
    match (kind, tier) {
        (UnitType::Catapult, 1) => Some((-0.0250, 40.892, 3.847)),
        (UnitType::Trebuchet, 1) => Some((-0.0479, 57.629, 3.847)),
        (UnitType::Trebuchet, 2) => Some((-0.3392, 110.570, 4.616)),
        _ => None,
    }
}

fn frame(age: f32) -> usize {
    if age < RELEASE {
        (age * 32.) as usize
    } else {
        8 + ((age - RELEASE) * 16.) as usize
    }
}

fn find(world: &WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    let i = world.entities.binary_search_by_key(&id, |e| e.id).ok()?;
    Some(&world.entities[i])
}

#[derive(Default)]
pub(crate) struct Engine {
    seen: Option<u32>,
    // At low frame rates both snapshots may already lack a fatality.
    last: Option<(u64, EntitySnapshot)>,
    swing: Option<(Vec2, f32)>,
    // Only populated on the render update which starts a new strike.
    pub(crate) fired: Option<(CombatState, EntitySnapshot)>,
    pub(crate) victim: Option<Entity>,
}

impl Engine {
    pub(super) fn sample(
        &mut self,
        battle: &View<'_>,
        actor: &EntitySnapshot,
        shown: Vec2,
        revealed: bool,
        dt: f32,
    ) -> Pose {
        let now = battle.current;
        let prev = battle
            .session
            .previous
            .as_ref()
            .filter(|p| p.tick < now.tick);
        if prev.is_none() {
            *self = Self::default();
        }
        self.fired = None;
        self.victim = None;
        let visible = |e: &EntitySnapshot| {
            let [x, _, z] = e.position;
            e.inside.is_none()
                && battle
                    .fog
                    .is_none_or(|f| f.shows(battle.viewer, e.owner, x, z))
        };
        let point = |e: &EntitySnapshot| Vec2::new(e.position[0], e.position[2]);
        let live = actor
            .combat
            .filter(|c| c.in_range)
            .and_then(|c| find(now, c.target));
        // If two ticks ran, the first may be the last one naming the
        // victim. A changed counter on that same attacker is still required.
        let missed = prev.and_then(|p| {
            let (tick, last) = self.last.as_ref()?;
            let c = find(p, actor.id)?.combat?;
            (matches!(p.tick.checked_sub(*tick), Some(1..=3))
                && c.in_range
                && c.target == last.id
                && find(p, last.id).is_none()
                && actor.combat.is_none_or(|a| a.strikes == c.strikes))
            .then_some(c)
        });
        let strike = missed.or(actor.combat);
        // Idle snapshots omit the counter. After loading an idle engine,
        // reacquiring a target during cooldown can expose an old strike.
        // Require fresh damage for a first shot with no known baseline.
        let confirmed = |c: &CombatState| {
            if let Some(n) = self.seen {
                return n.wrapping_add(1) == c.strikes;
            }
            prev.is_some_and(|p| {
                c.strikes != 0
                    && find(p, actor.id).is_some_and(|e| e.combat.is_none())
                    && find(p, c.target).is_some_and(|old| {
                        find(now, c.target).is_none_or(|new| {
                            old.health.zip(new.health).is_some_and(|(a, b)| b.0 < a.0)
                        })
                    })
            })
        };
        if let Some(c) = strike.filter(|c| {
            c.in_range
                && confirmed(c)
                && actor.inside.is_none()
                && battle
                    .session
                    .info
                    .as_ref()
                    .is_none_or(|info| info.map().is_land(actor.position[0], actor.position[2]))
        }) {
            let target = find(now, c.target)
                .or_else(|| find(prev?, c.target))
                .or_else(|| {
                    let (tick, last) = self.last.as_ref()?;
                    (last.id == c.target && matches!(now.tick.checked_sub(*tick), Some(1..=4)))
                        .then_some(last)
                });
            if let Some(target) = target.filter(|t| t.inside.is_none()) {
                // The shooter itself can still be in sight when the target
                // isn't. A zero aim keeps its row without turning toward
                // a position hidden by fog.
                let aim = if visible(target) {
                    point(target) - shown
                } else {
                    Vec2::ZERO
                };
                self.swing = revealed.then_some((aim, 0.));
                self.fired = Some((c, target.clone()));
            }
        }
        if let Some(c) = strike {
            self.seen = Some(c.strikes);
        }
        let foe = live.filter(|t| visible(t));
        match (&mut self.last, foe) {
            (Some((tick, e)), Some(t))
                if e.id == t.id && e.owner == t.owner && e.entity_type == t.entity_type =>
            {
                *tick = now.tick;
                e.position = t.position;
                e.facing = t.facing;
            }
            (_, t) => self.last = t.map(|t| (now.tick, t.clone())),
        }
        if !revealed {
            self.swing = None;
        }
        let mut pose = Pose {
            foe: foe.map(point),
            struck: self.fired.is_some(),
            frame: Some(LAST),
        };
        if let Some((aim, age)) = &mut self.swing {
            if !pose.struck && !battle.session.watching.as_ref().is_some_and(|w| w.paused) {
                *age += dt;
            }
            let index = frame(*age);
            // Finish the cast in its original direction. After release a
            // move order can take over from recovery immediately.
            let moving = prev.and_then(|p| find(p, actor.id)).is_some_and(|p| {
                point(actor).distance_squared(point(p)) > super::locomotion::JITTER_TILES.powi(2)
            });
            if index > LAST || (index > 9 && moving && live.is_none()) {
                self.swing = None;
            } else {
                pose.foe = Some(shown + *aim);
                pose.frame = Some(index);
            }
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::{scene_piece, scene_player};
    use crate::fog::FogOfWar;
    use crate::session::SimSession;
    use shared::{BuildingType, EntityType, PlayerId};

    fn engine(id: u64, x: f32) -> EntitySnapshot {
        let mut actor = scene_piece(
            EntityId(id),
            PlayerId(1),
            EntityType::Unit(UnitType::Trebuchet),
            x,
            0.,
        );
        actor.combat = Some(CombatState {
            target: EntityId(3),
            in_range: true,
            strikes: 1,
        });
        actor
    }

    fn castle() -> EntitySnapshot {
        scene_piece(
            EntityId(3),
            PlayerId(2),
            EntityType::Building(BuildingType::Castle),
            12.,
            0.,
        )
    }

    #[test]
    fn siege_finishes_one_confirmed_throw_across_two_ticks_and_a_retarget() {
        let mut engine_state = Engine::default();
        let mut session = SimSession::default();
        let mut now = WorldSnapshot::new(10);
        now.entities = vec![engine(1, 0.), castle()];
        let show = |state: &mut Engine, session: &SimSession, now: &WorldSnapshot, dt, shown| {
            state.sample(
                &View {
                    current: now,
                    session,
                    fog: None,
                    viewer: PlayerId(1),
                },
                &now.entities[0],
                Vec2::ZERO,
                shown,
                dt,
            )
        };
        // Loading during an idle cooldown omits the old counter. Seeing
        // that counter again with an undamaged target must not fire.
        let mut idle = now.clone();
        idle.tick -= 1;
        idle.entities[0].combat = None;
        assert!(!show(&mut engine_state, &session, &idle, 0., true).struck);
        session.previous = Some(idle.clone());
        assert!(!show(&mut engine_state, &session, &now, 0., true).struck);
        // A newly acquired target can still be struck on that very tick.
        let mut hit = now.clone();
        hit.entities[1].health = Some((350, 500));
        assert!(show(&mut Engine::default(), &session, &hit, 0., true).struck);
        session.previous = None;
        // A new observation starts at rest, however many shots were fired before it.
        assert!(!show(&mut engine_state, &session, &now, 0., true).struck);
        let mut kill = now.clone();
        kill.tick += 1;
        kill.entities.pop();
        kill.entities[0].combat.as_mut().unwrap().strikes += 1;
        session.previous = Some(kill.clone());
        now = kill;
        now.tick += 1;
        now.entities[0].combat = None;
        let fired = show(&mut engine_state, &session, &now, 0.2, true);
        assert_eq!(fired.frame, Some(0));
        assert!(fired.struck);
        assert_eq!(engine_state.fired.as_ref().unwrap().1.id, EntityId(3));
        now.entities.push(scene_piece(
            EntityId(4),
            PlayerId(2),
            EntityType::Unit(UnitType::Infantry),
            -8.,
            0.,
        ));
        now.entities[0].combat = Some(CombatState {
            target: EntityId(4),
            in_range: true,
            strikes: 2,
        });
        for i in 1..24 {
            let pose = show(
                &mut engine_state,
                &session,
                &now,
                if i <= 8 { 1. / 32. } else { 1. / 16. },
                true,
            );
            assert_eq!(pose.frame, Some(i));
            assert_eq!(pose.foe, Some(Vec2::X * 12.));
            assert!(!pose.struck);
            assert!(engine_state.fired.is_none());
        }
        assert_eq!(
            show(&mut engine_state, &session, &now, 1., true).foe,
            Some(Vec2::NEG_X * 8.)
        );
        now.entities[0].combat.as_mut().unwrap().strikes += 1;
        assert!(show(&mut engine_state, &session, &now, 0., true).struck);
        show(&mut engine_state, &session, &now, 0., false);
        assert_eq!(
            show(&mut engine_state, &session, &now, 0.1, true).frame,
            Some(LAST)
        );
        session.previous = Some(now.clone());
        now.entities[0].combat.as_mut().unwrap().strikes += 1;
        assert!(!show(&mut engine_state, &session, &now, 0., true).struck);
    }

    #[test]
    fn siege_stones_release_once_then_the_first_impact_brings_the_castle_down() {
        use crate::arrows::{fly_arrows, loose_arrows, Arrow, AwaitStone, Effect};
        use crate::presentation::{destruction, sync_presentation, SimVisual, VisualMap};
        use crate::session::MatchInfo;
        use crate::sound::{Cue, WorldSound};
        use bevy::prelude::*;
        use std::time::Duration;

        let session = SimSession {
            info: Some(MatchInfo::new(
                20,
                &shared::SkirmishSetup {
                    map: shared::MapKind::Open,
                    ..default()
                },
                default(),
            )),
            ..default()
        };
        let mut before = WorldSnapshot::new(10);
        let mut player = scene_player(PlayerId(1), "medieval_age");
        player.researched_techs.push("trebuchet_2".into());
        before.players.push(player);
        before.entities = vec![engine(1, 0.), engine(2, 6.), castle()];
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .init_resource::<destruction::DamageArt>()
            .init_resource::<crate::render::ShownBars>()
            .init_resource::<crate::render::curved_walls::CurvedWallNetwork>()
            .init_resource::<VisualMap>()
            .init_resource::<crate::input::SelectionState>()
            .init_resource::<crate::input::InputState>()
            .init_resource::<crate::game_state::PlayerCultures>()
            .init_resource::<crate::settings::Settings>()
            .init_resource::<crate::crops::FarmStages>()
            .add_message::<WorldSound>()
            .insert_resource(State::new(crate::game_state::GameState::InGame))
            .insert_non_send(session);
        let mut systems = Schedule::default();
        systems.add_systems(
            (
                sync_presentation,
                loose_arrows,
                fly_arrows,
                destruction::collapse,
            )
                .chain(),
        );
        let w = app.world_mut();
        let mut step = |w: &mut World, ms| {
            w.resource_mut::<Time>()
                .advance_by(Duration::from_millis(ms));
            systems.run(w);
            w.resource_mut::<Messages<WorldSound>>()
                .drain()
                .map(|s| s.cue)
                .collect::<Vec<_>>()
        };
        let count = |w: &mut World| w.query::<&Arrow>().iter(w).count();
        let mut kill = before.clone();
        kill.tick += 1;
        kill.entities.pop();
        for actor in &mut kill.entities {
            actor.combat.as_mut().unwrap().strikes += 1;
        }
        // No unit textures in this world. Supply only a structure for the
        // detached castle so we can observe a real collapse and its audio.
        let start = |w: &mut World, step: &mut dyn FnMut(&mut World, u64) -> Vec<Cue>| {
            w.non_send_mut::<SimSession>().show(before.clone(), true);
            assert!(step(w, 0).is_empty());
            assert!(step(w, 0).is_empty());
            let root = w.resource::<VisualMap>().root(EntityId(3)).unwrap();
            w.entity_mut(root).insert(destruction::Structure::new(4));
            w.non_send_mut::<SimSession>().show(kill.clone(), false);
            assert!(step(w, 100).is_empty());
            assert!(w.get::<SimVisual>(root).is_none());
            assert!(w.get::<AwaitStone>(root).is_some());
            assert_eq!(count(w), 2);
            root
        };
        let root = start(w, &mut step);
        assert_eq!(step(w, 50), [Cue::Siege; 2]);
        w.insert_resource(State::new(crate::game_state::GameState::Paused));
        assert!(step(w, 1000).is_empty());
        w.insert_resource(State::new(crate::game_state::GameState::InGame));
        assert!(step(w, 199).is_empty());
        let hidden = |w: &mut World| {
            w.query_filtered::<&Visibility, With<Arrow>>()
                .iter(w)
                .all(|v| *v == Visibility::Hidden)
        };
        assert!(hidden(w));
        assert!(step(w, 2).is_empty());
        assert!(!hidden(w));
        let first = crate::iso::grid_to_screen(-0.3392, 0.) + Vec2::Y * 110.57;
        assert!(w
            .query_filtered::<&Transform, With<Arrow>>()
            .iter(w)
            .any(|t| t.translation.truncate().distance(first) < 0.01));
        assert!(step(w, 249).is_empty());
        assert!(w.get::<AwaitStone>(root).is_some());
        assert_eq!(step(w, 2), [Cue::StoneHit, Cue::Collapse]);
        assert_eq!(w.query::<&destruction::Remains>().iter(w).count(), 1);
        assert_eq!(w.query::<&Effect>().iter(w).count(), 1);
        assert_eq!(count(w), 1);
        assert_eq!(step(w, 90), [Cue::StoneHit]);
        assert_eq!(count(w), 0);
        // A seek during windup drops both stones and the detached picture.
        let root = start(w, &mut step);
        w.non_send_mut::<SimSession>().show(kill.clone(), true);
        assert!(step(w, 1000).is_empty());
        assert!(w.get_entity(root).is_err());
        assert_eq!(count(w), 0);
        assert_eq!(w.query::<&destruction::Remains>().iter(w).count(), 1);
        // Concealing the victim discards its picture and both landings.
        let root = start(w, &mut step);
        let mut fog = FogOfWar::new(16, default(), default());
        fog.restamp(&[(Vec2::ZERO, 7.)]);
        w.insert_resource(fog);
        assert_eq!(step(w, 250), [Cue::Siege; 2]);
        assert!(w.get_entity(root).is_err());
        assert!(step(w, 400).is_empty());
        assert_eq!(count(w), 0);
        // From the defender's side only the visible approach and the
        // landings are seen and heard. No ratchet behind the fog.
        w.resource_mut::<crate::input::SelectionState>()
            .active_player = PlayerId(2);
        w.resource_mut::<FogOfWar>().restamp(&[(Vec2::X * 12., 2.)]);
        start(w, &mut step);
        assert!(step(w, 250).is_empty());
        assert!(hidden(w));
        assert!(step(w, 210).is_empty());
        assert!(!hidden(w));
        assert_eq!(step(w, 41), [Cue::StoneHit, Cue::Collapse]);
        assert_eq!(step(w, 91), [Cue::StoneHit]);
        assert_eq!(count(w), 0);
    }
}
