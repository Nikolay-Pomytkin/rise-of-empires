//! Keep a confirmed blow on screen even when damage has already removed
//! the target. Only the simulation can start a strike.

use bevy::prelude::Vec2;
use shared::{CombatState, EntityId, EntitySnapshot, PlayerId, UnitType, WorldSnapshot};

use super::{
    attack_pose, combat_motion, entity_of, grid_of, CitizenAnim, CitizenVisual, FogOfWar,
    SimSession,
};
use crate::render::SheetAnim;

const LAST: usize = 17;
const FPS: f32 = 27.;

/// Melee contact is halfway through the stroke. Ranged soldiers start at
/// release. Their aim stays on the target through recoil and reloading,
/// even when the gun's own clock drives the displayed frame.
fn contact(kind: UnitType, frames: usize) -> Option<usize> {
    match (kind, frames) {
        (UnitType::Citizen | UnitType::Infantry | UnitType::Cavalry, 18) => Some(9),
        (UnitType::Archer | UnitType::MountedArcher, 18) => Some(0),
        _ => None,
    }
}

pub(super) enum Timing {
    Stroke(usize),
    // The gun's own clock drives recoil. Only keep its firing direction.
    Gun { recoiling: bool },
}

pub(super) fn timing(unit: &CitizenVisual, shot: &SheetAnim) -> Option<Timing> {
    if combat_motion::heavy_gun(unit.kind, unit.look) {
        Some(Timing::Gun {
            recoiling: unit.anim == CitizenAnim::Attack
                && unit.clock * shot.fps < shot.frames as f32,
        })
    } else {
        contact(unit.kind, shot.frames).map(Timing::Stroke)
    }
}

pub(super) struct View<'a> {
    pub session: &'a SimSession,
    pub current: &'a WorldSnapshot,
    pub fog: Option<&'a FogOfWar>,
    pub viewer: PlayerId,
}

impl View<'_> {
    fn visible(&self, world: &WorldSnapshot, id: EntityId) -> Option<Vec2> {
        let index = world.entities.binary_search_by_key(&id, |e| e.id).ok()?;
        let target = &world.entities[index];
        let [x, _, z] = target.position;
        let visible = target.inside.is_none()
            && self
                .fog
                .is_none_or(|fog| fog.shows(self.viewer, target.owner, x, z));
        visible.then_some(Vec2::new(x, z))
    }
}

/// Idle snapshots omit the strike count. A newly raised soldier starts
/// at zero, but one found idle after a seek may already have fought.
#[derive(Clone, Copy)]
pub(crate) struct StrikeCount(Option<u32>);

impl Default for StrikeCount {
    fn default() -> Self {
        Self(Some(0))
    }
}

impl StrikeCount {
    pub(crate) fn new(combat: Option<CombatState>, after_seek: bool) -> Self {
        Self(combat.map(|c| c.strikes).or((!after_seek).then_some(0)))
    }

    /// The pose and its missile must agree on whether a shot was fired.
    pub(crate) fn observe(
        &mut self,
        actor: &EntitySnapshot,
        previous: Option<&WorldSnapshot>,
        now: &WorldSnapshot,
    ) -> u32 {
        let Some(c) = actor.combat else {
            return 0;
        };
        if let Some(seen) = self.0.replace(c.strikes) {
            return c.strikes.wrapping_sub(seen);
        }
        // Reacquiring during cooldown also exposes the old count. If we
        // missed a tick, its snapshot may still supply the missing count.
        let Some(prev) = previous.filter(|p| p.tick < now.tick && c.in_range) else {
            return 0;
        };
        let Some(shooter) = entity_of(prev, actor.id) else {
            return 0;
        };
        if let Some(before) = shooter.combat {
            return c.strikes.wrapping_sub(before.strikes);
        }
        // Without a count, require fresh damage or a death. Show only one
        // shot, even if a tower has loosed hundreds since the match began.
        u32::from(
            c.strikes != 0
                && entity_of(prev, c.target).is_some_and(|old| {
                    entity_of(now, c.target).is_none_or(|new| {
                        old.health
                            .zip(new.health)
                            .is_some_and(|(a, b)| a.1 == b.1 && b.0 < a.0)
                    })
                }),
        )
    }
}

#[derive(Default)]
pub(super) struct Playback {
    seen: StrikeCount,
    contact: Option<(EntityId, u64)>,
    /// Direction of the last visible foe in reach, even if two ticks run
    /// between frames and both retained snapshots have lost the victim.
    last_aim: Option<Vec2>,
    blow: Option<Blow>,
}

struct Blow {
    tick: u64,
    melee: Option<EntityId>,
    alpha: f32,
    aim: Vec2,
    cooldown: u32,
}

pub(super) struct Pose {
    pub foe: Option<Vec2>,
    pub struck: bool,
    pub frame: Option<usize>,
}

impl Playback {
    /// Keep counting strikes in fog, but never replay hidden motion when
    /// the attacker comes back into sight.
    pub fn conceal(&mut self) {
        self.contact = None;
        self.last_aim = None;
        self.blow = None;
    }

    pub fn active(&self) -> bool {
        self.blow.is_some() || self.last_aim.is_some()
    }

    pub fn new(combat: Option<CombatState>, after_seek: bool) -> Self {
        Self {
            seen: StrikeCount::new(combat, after_seek),
            ..Self::default()
        }
    }

    pub(super) fn melee_contact(&self, tick: u64) -> Option<EntityId> {
        self.blow.as_ref().filter(|blow| blow.tick == tick)?.melee
    }

    /// At low frame rates we may first see the fatal strike one tick late.
    /// Require its actual counter, the same visible opponent, and a death.
    fn missed_kill(
        &self,
        previous: &WorldSnapshot,
        actor: &EntitySnapshot,
    ) -> Option<(CombatState, Vec2)> {
        let (target, tick) = self.contact?;
        let aim = self.last_aim?;
        if !matches!(previous.tick.checked_sub(tick), Some(1..=3)) {
            return None;
        }
        let i = previous
            .entities
            .binary_search_by_key(&actor.id, |e| e.id)
            .ok()?;
        let strike = previous.entities[i].combat?;
        (strike.target == target
            && strike.in_range
            && Some(strike.strikes) != self.seen.0
            && actor.combat.is_none_or(|c| c.strikes == strike.strikes)
            && grid_of(previous, target).is_none())
        .then_some((strike, aim))
    }

    pub fn sample(
        &mut self,
        view: &View<'_>,
        entity: &EntitySnapshot,
        kind: UnitType,
        shown: Vec2,
        on_water: bool,
        timing: Option<Timing>,
    ) -> Pose {
        let now = view.current;
        let previous = view.session.previous.as_ref().filter(|p| p.tick < now.tick);
        // A load, seek or keyframe replaces the snapshots. Never replay a
        // strike already in progress in the replacement.
        if previous.is_none() {
            *self = Self::new(entity.combat, view.session.watching() && now.tick > 0);
        }
        let timing = timing.filter(|_| !on_water);
        let missed = previous
            .filter(|_| matches!(timing, Some(Timing::Stroke(1..) | Timing::Gun { .. })))
            .and_then(|p| self.missed_kill(p, entity));
        let struck = if let Some((strike, _)) = missed {
            self.seen.0 = Some(strike.strikes);
            true
        } else {
            self.seen.observe(entity, previous, now) > 0
        };
        let target = attack_pose(
            &mut self.contact,
            entity.combat,
            now.tick,
            kind.is_land_military() && kind != UnitType::MountedArcher && !on_water,
        );
        let Some(timing) = timing else {
            self.blow = None;
            self.last_aim = None;
            return Pose {
                foe: target.and_then(|id| grid_of(now, id)),
                struck,
                frame: None,
            };
        };
        let mut pose = Pose {
            foe: target.and_then(|id| view.visible(now, id)),
            struck,
            // At rest, an archer holds a new arrow and a swordsman guards.
            frame: match timing {
                Timing::Stroke(0) => Some(LAST),
                Timing::Stroke(_) => Some(0),
                Timing::Gun { .. } => None,
            },
        };
        self.last_aim = pose.foe.map(|foe| foe - shown);
        if struck {
            // The victim is missing on the very tick it was struck. Only
            // recover a position the player could see, never one in fog.
            if let Some((_, aim)) = missed {
                pose.foe = Some(shown + aim);
            } else if let Some(id) =
                target.filter(|&id| pose.foe.is_none() && grid_of(now, id).is_none())
            {
                pose.foe = previous.and_then(|prev| view.visible(prev, id));
            }
            let def = view
                .session
                .info
                .as_ref()
                .and_then(|info| info.unit_def_of(entity.owner, kind));
            self.blow = pose.foe.map(|foe| Blow {
                tick: now.tick,
                melee: if matches!(timing, Timing::Stroke(1..))
                    && def.is_none_or(|d| !d.is_ranged())
                {
                    missed.map(|(c, _)| c.target).or(target)
                } else {
                    None
                },
                alpha: view.session.alpha,
                aim: foe - shown,
                cooldown: def.map_or(0, |d| d.attack_cooldown_ticks),
            });
        }
        let Some(blow) = &self.blow else {
            return pose;
        };
        // Dropping a dead target is normal. A new move or chase, though,
        // should take over straight away.
        if target.is_none()
            && previous
                .and_then(|p| grid_of(p, entity.id))
                .is_some_and(|from| {
                    let [x, _, z] = entity.position;
                    from.distance_squared(Vec2::new(x, z)) > super::locomotion::JITTER_TILES.powi(2)
                })
        {
            self.blow = None;
            return pose;
        }
        let hit = match timing {
            Timing::Gun { recoiling } => {
                if struck || recoiling {
                    pose.foe = Some(shown + blow.aim);
                } else {
                    self.blow = None;
                }
                return pose;
            }
            Timing::Stroke(hit) => hit,
        };
        let elapsed = now.tick.saturating_sub(blow.tick) as f32;
        let rate = view.session.tick_rate.max(1) as f32;
        let frames_per_tick = FPS / rate;
        let recovery =
            hit + ((elapsed + view.session.alpha - blow.alpha) * frames_per_tick) as usize;
        if recovery <= LAST {
            // A new opponent may already be behind the attacker. Finish
            // the stroke in its original direction before turning around.
            pose.foe = Some(shown + blow.aim);
            pose.frame = Some(recovery);
        } else if pose.foe.is_none() || elapsed >= blow.cooldown as f32 {
            self.blow = None;
        } else if hit > 0 {
            // Prepare the next swing during the final part of the reload.
            // Never play through contact until the strike actually arrives.
            let remaining = (blow.cooldown as f32 - elapsed - view.session.alpha) * frames_per_tick;
            pose.frame = Some(((hit as f32 - remaining) as usize).min(hit - 1));
        }
        pose
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_piece;
    use shared::EntityType;

    struct Fight {
        actor: EntitySnapshot,
        world: WorldSnapshot,
        session: SimSession,
        playback: Playback,
    }

    impl Fight {
        fn new(kind: UnitType) -> Self {
            let unit = |n, owner, x| scene_piece(EntityId(n), owner, EntityType::Unit(kind), x, 0.);
            let mut actor = unit(1, PlayerId::PLAYER_1, 0.);
            let mut before = WorldSnapshot::new(9);
            before.entities = vec![
                actor.clone(),
                unit(2, PlayerId::PLAYER_2, 1.),
                unit(3, PlayerId::PLAYER_2, -1.),
            ];
            actor.combat = Some(CombatState {
                target: EntityId(2),
                strikes: 1,
                in_range: true,
            });
            let mut world = before.clone();
            world.tick = 10;
            Self {
                actor,
                world,
                session: SimSession {
                    previous: Some(before),
                    tick_rate: 20,
                    alpha: 0.9,
                    ..SimSession::default()
                },
                playback: Playback::default(),
            }
        }

        fn show(&mut self, fog: Option<&FogOfWar>) -> Pose {
            let EntityType::Unit(kind) = self.actor.entity_type else {
                unreachable!()
            };
            self.playback.sample(
                &View {
                    session: &self.session,
                    current: &self.world,
                    viewer: PlayerId::PLAYER_1,
                    fog,
                },
                &self.actor,
                kind,
                Vec2::ZERO,
                false,
                contact(kind, 18).map(Timing::Stroke),
            )
        }
    }

    #[test]
    fn an_idle_archer_after_a_seek_holds_its_pose_until_a_hit() {
        let mut f = Fight::new(UnitType::Archer);
        f.session.watching = crate::replay::tests::short_replay().watching;
        let mut fight = f.actor.combat.take().unwrap();
        fight.strikes = 7;
        // A replacement can keep an existing visual or spawn it anew.
        f.session.previous = Some(f.world.clone());
        assert!(!f.show(None).struck);
        f.world.tick += 1;
        f.actor.combat = Some(fight);
        let guard = f.show(None);
        assert!(!guard.struck);
        assert_eq!(guard.frame, Some(LAST));
        f.playback = Playback::new(None, true);
        assert!(!f.show(None).struck);
        // The same counter with fresh damage on the first visible tick.
        f.playback = Playback::new(None, true);
        f.world.entities[1].health.as_mut().unwrap().0 -= 1;
        let release = f.show(None);
        assert!(release.struck);
        assert_eq!(release.frame, Some(0));
        assert_eq!(f.playback.melee_contact(f.world.tick), None);
        assert!(!f.show(None).struck);
        // A lethal hit leaves only the previous picture to aim at.
        f.playback = Playback::new(None, true);
        f.world.entities.remove(1);
        let kill = f.show(None);
        assert!(kill.struck);
        assert_eq!(kill.foe, Some(Vec2::X));
    }

    #[test]
    fn lethal_hit_lands_once_and_does_not_turn_to_a_new_victim_mid_swing() {
        let mut f = Fight::new(UnitType::Cavalry);
        f.world.entities.remove(1);
        let hit = f.show(None);
        assert!(hit.struck);
        assert_eq!(hit.foe, Some(Vec2::X));
        assert_eq!(hit.frame, Some(9));
        // A paused frame.
        let hold = f.show(None);
        assert!(!hold.struck);
        assert_eq!(hold.frame, hit.frame);
        f.actor.combat.as_mut().unwrap().target = EntityId(3);
        f.world.tick += 1;
        let recovery = f.show(None);
        assert_eq!(recovery.foe, Some(Vec2::X));
        assert_eq!(recovery.frame, Some(10));
        f.world.tick += 6;
        let guard = f.show(None);
        assert_eq!(guard.foe, Some(-Vec2::X));
        assert_eq!(guard.frame, Some(0));
        assert!(!guard.struck);
    }

    #[test]
    fn a_fallen_target_can_be_forgotten_but_a_move_always_interrupts() {
        let mut f = Fight::new(UnitType::Infantry);
        f.world.entities.remove(1);
        f.show(None);
        f.actor.combat = None;
        f.world.tick += 1;
        assert_eq!(f.show(None).foe, Some(Vec2::X));
        f.actor.position[0] -= 0.1;
        assert_eq!(f.show(None).foe, None);
        assert!(!f.playback.active());
        f.actor.combat = Some(CombatState {
            target: EntityId(3),
            strikes: 1,
            in_range: true,
        });
        assert_eq!(f.show(None).frame, Some(0));
    }

    #[test]
    fn two_ticks_in_one_frame_keep_a_confirmed_melee_kill() {
        let mut f = Fight::new(UnitType::Infantry);
        f.actor.combat.as_mut().unwrap().strikes = 0;
        assert_eq!(f.show(None).foe, Some(Vec2::X));
        let before = f.session.previous.as_mut().unwrap();
        before.tick = 11;
        before.entities.remove(1);
        before.entities[0].combat = Some(CombatState {
            target: EntityId(2),
            strikes: 1,
            in_range: true,
        });
        f.world.entities.remove(1);
        f.world.tick = 12;
        f.actor.combat = None;
        let hit = f.show(None);
        assert!(hit.struck);
        assert_eq!(hit.foe, Some(Vec2::X));
        assert_eq!(hit.frame, Some(9));
        assert!(!f.show(None).struck);
    }

    #[test]
    fn no_strike_from_a_load_or_a_target_under_fog() {
        let mut f = Fight::new(UnitType::Infantry);
        f.world.entities.remove(1);
        let fog = FogOfWar::new(8, Default::default(), Default::default());
        assert_eq!(f.show(Some(&fog)).foe, None);
        assert_eq!(f.show(None).foe, None);
        f.actor.combat.as_mut().unwrap().target = EntityId(3);
        f.actor.combat.as_mut().unwrap().strikes = 5;
        f.session.previous = Some(f.world.clone());
        let guard = f.show(None);
        assert!(!guard.struck);
        assert_eq!(guard.frame, Some(0));
    }

    #[test]
    fn hidden_attacks_do_not_resume_when_the_unit_reappears() {
        let mut f = Fight::new(UnitType::Infantry);
        assert_eq!(f.show(None).frame, Some(9));
        f.playback.conceal();
        f.world.tick += 1;
        let guard = f.show(None);
        assert!(!guard.struck);
        assert_eq!(guard.frame, Some(0));
    }

    #[test]
    fn windup_cannot_reach_contact_without_a_second_blow() {
        let mut f = Fight::new(UnitType::Infantry);
        assert_eq!(f.show(None).frame, Some(9));
        f.playback.blow.as_mut().unwrap().cooldown = 22;
        f.world.tick += 15;
        assert_eq!(f.show(None).frame, Some(0));
        f.world.tick += 6;
        assert_eq!(f.show(None).frame, Some(8));
        f.world.tick += 1;
        assert_eq!(f.show(None).frame, Some(0));
        f.actor.combat.as_mut().unwrap().strikes += 1;
        assert_eq!(f.show(None).frame, Some(9));
    }

    #[test]
    fn shooters_show_the_release_even_late_in_a_tick_then_hold_aim() {
        for kind in [UnitType::Archer, UnitType::MountedArcher] {
            let mut f = Fight::new(kind);
            assert_eq!(f.show(None).frame, Some(0));
            f.world.tick += 2;
            assert_eq!(f.show(None).frame, Some(2));
            f.world.tick += 12;
            assert_eq!(f.show(None).frame, Some(17));
            assert_eq!(contact(kind, 8), None);
        }
        assert_eq!(contact(UnitType::Cavalry, 8), None);
    }
}
