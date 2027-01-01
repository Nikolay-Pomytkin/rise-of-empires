//! A flinch is layered over the current pose. It can't restart a firing
//! sequence, delay a walk or move the ground point used by picking and fog.
use super::{locomotion, CitizenAnim, CitizenVisual, UnitLook};
use crate::render::CitizenArt;
use bevy::prelude::*;
use shared::{EntityId, EntitySnapshot, SignatureArt, UnitType};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reload {
    // A soldier's idle would stand up or sling the weapon.
    Aimed,
    // The resting barrel is in battery. Let exhaust and pennants move again.
    Idle,
}

fn reload(kind: UnitType, look: UnitLook) -> Option<Reload> {
    use SignatureArt::*;
    use UnitLook::{Era, Signature};
    use UnitType::*;
    match (kind, look) {
        (Archer, Era(3 | 4) | Signature(Streltsy | LegionGunner)) | (MountedArcher, Era(3)) => {
            Some(Reload::Aimed)
        }
        (Catapult, Era(2..=4) | Signature(Type63))
        | (Trebuchet, Era(3 | 4) | Signature(K9))
        | (Cavalry, Era(4) | Signature(Churchill | T34))
        | (MountedArcher, Era(4)) => Some(Reload::Idle),
        _ => None,
    }
}

pub(super) fn heavy_gun(kind: UnitType, look: UnitLook) -> bool {
    reload(kind, look) == Some(Reload::Idle)
}

impl Reload {
    /// A new strike always gets the release frame. Re-entering range or
    /// receiving a late sheet without a new strike cannot fire the gun.
    fn sample(
        self,
        struck: bool,
        elapsed: Option<f32>,
        duration: f32,
        idle_ready: bool,
    ) -> (CitizenAnim, Option<f32>) {
        let clock = if struck {
            0.
        } else {
            elapsed.unwrap_or(duration)
        };
        if self == Self::Idle && clock >= duration && idle_ready {
            (CitizenAnim::Idle, None)
        } else {
            (CitizenAnim::Attack, Some(clock))
        }
    }
}

/// Keep the aim chosen by the attacker. The real idle animation uses
/// the normal per-unit phase and changes body, team and silhouette together.
pub(super) fn gun_pose(
    actor: &CitizenVisual,
    looks: &CitizenArt,
    struck: bool,
    live: bool,
    dt: f32,
) -> (CitizenAnim, Option<f32>) {
    let Some(mode) = reload(actor.kind, actor.look) else {
        return (CitizenAnim::Attack, None);
    };
    let shot = looks.anim(CitizenAnim::Attack);
    mode.sample(
        live && struck,
        (live && actor.anim == CitizenAnim::Attack).then_some(actor.clock + dt),
        shot.frames as f32 / shot.fps,
        looks.anim(CitizenAnim::Idle).here,
    )
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn breathing(id: EntityId, held: f32) -> f32 {
    let offset = locomotion::beat_offset(id.0, 1.);
    let phase = held / (1.45 + 0.45 * offset) + offset;
    ease(held / 0.18) * (std::f32::consts::TAU * phase).sin()
}

const BRACE: f32 = 0.065;
const SETTLED: f32 = 0.24;
const RESET: f32 = 0.56;

pub(super) struct Reaction {
    health: Option<(u32, u32)>,
    age: f32,
    lean: f32,
    // A visible loss of health can be claimed by one projectile on
    // that frame. A later volley must not postpone it a second time.
    incoming: Option<Entity>,
    fresh: bool,
}

impl Reaction {
    pub fn new(health: Option<(u32, u32)>) -> Self {
        Self {
            health,
            age: RESET,
            lean: 0.,
            incoming: None,
            fresh: false,
        }
    }

    fn sample(&mut self, health: Option<(u32, u32)>, heading: f32, dt: f32) -> f32 {
        self.fresh = false;
        let before = std::mem::replace(&mut self.health, health);
        let (Some((was, max)), Some((now, cap))) = (before, health) else {
            self.age = RESET;
            self.incoming = None;
            return 0.;
        };
        if max != cap || now == 0 {
            self.age = RESET;
            self.incoming = None;
            return 0.;
        }
        if self.incoming.is_some() {
            return 0.;
        }
        // At high replay speeds a single frame can span the whole flinch.
        // Give the impact one frame at full weight before recovering.
        self.age = if self.age == 0. && dt >= SETTLED {
            BRACE
        } else {
            (self.age + dt).min(RESET)
        };
        if now < was && self.age >= RESET {
            // Brace back from the displayed facing, never from the position
            // of an unseen attacker. Keep that direction through a turn.
            let (sin, cos) = heading.sin_cos();
            self.lean = (cos - sin).clamp(-1., 1.);
            self.age = 0.;
            self.fresh = true;
        }
        if self.age < BRACE {
            ease(self.age / BRACE)
        } else {
            ease((SETTLED - self.age) / (SETTLED - BRACE))
        }
    }
}

impl CitizenVisual {
    /// A sword has already landed. No shot, even one still in flight,
    /// should delay this reaction or trigger it a second time.
    pub(super) fn melee_impact(&mut self) {
        self.reaction.incoming = None;
        self.reaction.fresh = false;
    }

    pub(crate) fn awaiting(&self, shot: Entity) -> Option<Vec2> {
        (self.reaction.incoming == Some(shot)).then_some(self.last_grid)
    }

    /// Called after health was sampled, while the first pose of a hit
    /// is still at rest. No change in health means no reaction to delay.
    pub(crate) fn wait_for_impact(&mut self, shot: Entity) -> bool {
        if !self.reaction.fresh || self.reaction.incoming.is_some() {
            return false;
        }
        self.reaction.incoming = Some(shot);
        true
    }

    pub(crate) fn impact(&mut self, shot: Entity, visible: bool) {
        if self.reaction.incoming == Some(shot) {
            self.reaction.incoming = None;
            if !visible {
                self.reaction.age = RESET;
            }
        }
    }

    pub(super) fn react(
        &mut self,
        mut transform: Mut<Transform>,
        entity: &EntitySnapshot,
        art: &super::ArtAssets,
        visible: bool,
        advanced: bool,
        dt: f32,
    ) {
        use UnitType::*;
        if !matches!(
            self.kind,
            Citizen | Scout | Infantry | Archer | Cavalry | MountedArcher
        ) {
            return;
        }
        let mounted = matches!(self.kind, Cavalry | MountedArcher);
        let shown = visible && !self.afloat() && !self.held;
        // The chariot and armoured vehicles should not flex like a horse.
        let rigid = self.vehicle() || (self.kind == MountedArcher && self.look == UnitLook::Era(1));
        let health = entity.health.filter(|_| shown && !rigid);
        if !advanced {
            self.reaction = Reaction::new(health);
        }
        let hit = self.reaction.sample(health, self.displayed_heading(), dt);
        let breath = if shown
            && self.anim == CitizenAnim::Attack
            && reload(self.kind, self.look) == Some(Reload::Aimed)
        {
            self.looks(art)
                .map(|look| look.anim(CitizenAnim::Attack))
                .filter(|s| s.here)
                .map_or(0., |sheet| {
                    breathing(entity.id, self.clock - sheet.frames as f32 / sheet.fps)
                })
        } else {
            0.
        };
        // Pivot at the feet. At map scale a hit moves a shoulder about
        // two pixels, a breath less than one. Children inherit both.
        let (lean, height) = if mounted {
            // The saddle dips under the rider, then rises a little as
            // the horse takes the weight. A long stance needs less roll.
            let t = ((self.reaction.age - 0.16) / 0.20).clamp(0., 1.);
            let rebound = 4. * t * (1. - t);
            (
                0.026 * self.reaction.lean * (hit - 0.22 * rebound) + 0.009 * breath,
                1. - 0.039 * hit + 0.011 * rebound + 0.016 * breath,
            )
        } else {
            (
                0.048 * self.reaction.lean * hit + 0.009 * breath,
                1. - 0.047 * hit + 0.016 * breath,
            )
        };
        let rotation = if lean == 0. {
            Quat::IDENTITY
        } else {
            Quat::from_rotation_z(lean)
        };
        if transform.rotation != rotation {
            transform.rotation = rotation;
        }
        if transform.scale.y != height {
            transform.scale.y = height;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_eightfold_replay_still_shows_the_hit_at_thirty_fps() {
        let mut hit = Reaction::new(Some((100, 100)));
        let dt = 8. / 30.;
        let mut frame = |dt| hit.sample(Some((85, 100)), 0., dt);
        assert_eq!(frame(dt), 0.);
        assert_eq!(frame(dt), 1.);
        assert_eq!(frame(0.), 1.);
        assert_eq!(frame(dt), 0.);
    }

    #[test]
    fn concentrated_fire_cannot_reverse_a_brace_or_hold_it_down() {
        let mut hit = Reaction::new(Some((100, 100)));
        let sample = |hit: &mut Reaction, hp, dt| hit.sample(Some((hp, 100)), 0., dt);
        assert_eq!(sample(&mut hit, 95, 0.04), 0.);
        assert_eq!(sample(&mut hit, 90, BRACE), 1.);
        assert_eq!(hit.sample(Some((89, 100)), std::f32::consts::PI, 0.), 1.);
        assert_eq!(hit.lean, 1.);
        let easing = sample(&mut hit, 88, 0.09);
        assert!(easing > 0. && easing < 1.);
        assert_eq!(sample(&mut hit, 87, 0.1), 0.);
        assert_eq!(sample(&mut hit, 86, 0.1), 0.);
        assert_eq!(sample(&mut hit, 86, RESET), 0.);
        sample(&mut hit, 85, 0.01);
        assert_eq!(sample(&mut hit, 85, BRACE), 1.);
    }

    #[test]
    fn no_phantom_damage_from_fog_heals_or_a_change_in_max_health() {
        let mut hit = Reaction::new(None);
        for health in [
            Some((100, 100)),
            Some((90, 120)),
            Some((95, 120)),
            None,
            Some((60, 120)),
        ] {
            assert_eq!(hit.sample(health, 0., 1.), 0.);
            assert_eq!(hit.sample(health, 0., BRACE), 0.);
        }
        hit.sample(Some((50, 120)), 0., 1.);
        assert_eq!(hit.sample(None, 0., BRACE), 0.);
        assert_eq!(hit.sample(Some((45, 120)), 0., BRACE), 0.);
    }

    #[test]
    fn only_land_guns_rest_between_shots_and_never_replay_a_flash() {
        use SignatureArt::*;
        use UnitLook::{Era, Signature};
        use UnitType::*;
        for (kind, look) in [
            (Cavalry, Era(3)),
            (Cavalry, Signature(Gendarme)),
            (Archer, Era(2)),
            (MountedArcher, Era(2)),
            (Trebuchet, Era(2)),
            (HeavyWarship, Signature(Yamato)),
        ] {
            assert!(reload(kind, look).is_none());
        }
        let gun = reload(Trebuchet, Signature(K9)).unwrap();
        let duration = 8. / 7.;
        let fire = |t| (CitizenAnim::Attack, Some(t));
        assert_eq!(gun.sample(true, None, duration, true), fire(0.));
        assert_eq!(gun.sample(false, Some(1.), duration, true), fire(1.));
        assert_eq!(gun.sample(false, Some(3.), duration, false), fire(3.));
        for clock in [Some(duration), Some(3.), None] {
            assert_eq!(
                gun.sample(false, clock, duration, true),
                (CitizenAnim::Idle, None)
            );
        }
        assert_eq!(gun.sample(true, Some(6.), duration, true), fire(0.));
    }

    #[test]
    fn held_rifles_stay_low_and_breathe_out_of_phase_after_recoil() {
        use UnitLook::{Era, Signature};
        use UnitType::{Archer, MountedArcher};
        for (kind, look) in [
            (Archer, Era(3)),
            (Archer, Era(4)),
            (MountedArcher, Era(3)),
            (Archer, Signature(SignatureArt::Streltsy)),
            (Archer, Signature(SignatureArt::LegionGunner)),
        ] {
            let rifle = reload(kind, look).unwrap();
            let frame = |strike, clock| {
                let (pose, time) = rifle.sample(strike, clock, 18. / 27., true);
                assert_eq!(pose, CitizenAnim::Attack);
                ((time.unwrap() * 27.) as usize).min(17)
            };
            assert_eq!(frame(true, Some(1.)), 0);
            for i in 1..18 {
                assert_eq!(frame(false, Some((i as f32 + 0.5) / 27.)), i);
            }
            assert_eq!(frame(false, Some(1.)), 17);
            assert_eq!(frame(false, None), 17);
        }
        assert_eq!(breathing(EntityId(1), -0.1), 0.);
        assert_eq!(breathing(EntityId(2), 0.), 0.);
        let a = breathing(EntityId(1), 0.4);
        let b = breathing(EntityId(2), 0.4);
        assert!((a - b).abs() > 0.5);
        assert_eq!(a, breathing(EntityId(1), 0.4));
    }
}
