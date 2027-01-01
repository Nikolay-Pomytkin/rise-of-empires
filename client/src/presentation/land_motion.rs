//! Aimed land movement and foot contact on the longest running stride.

use bevy::prelude::Vec2;

use super::{locomotion::Travel, strikes, CitizenAnim, CitizenVisual, UnitLook};
use crate::render::SheetAnim;

/// Follow the shortest arc at a fixed angular speed. Keep the angle
/// between rows so a high refresh rate cannot strand a partial turn.
pub(super) fn turn(unit: &CitizenVisual, dt: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    if !dt.is_finite() || dt <= 0. || unit.turn_heading == unit.heading {
        return unit.turn_heading;
    }
    let half_turn = if unit.vehicle() {
        0.24
    } else if matches!(
        unit.kind,
        shared::UnitType::Cavalry | shared::UnitType::MountedArcher
    ) {
        0.20
    } else {
        0.16
    };
    let limit = PI * dt / half_turn;
    let delta = super::locomotion::angle_delta(unit.turn_heading, unit.heading);
    if delta.abs() <= limit {
        unit.heading
    } else {
        (unit.turn_heading + limit.copysign(delta)).rem_euclid(TAU)
    }
}

/// A moving skirmisher must finish the release before switching back to
/// travel. The Armoured Car fires at the start and one eighth of the way
/// into the clip. Keep both flashes and their recoil at any sample rate.
pub(super) fn mounted_firing(
    unit: &CitizenVisual,
    pose: &strikes::Pose,
    attack: &SheetAnim,
    dt: f32,
) -> bool {
    if pose.struck {
        return true;
    }
    if let Some(frame) = pose.frame {
        return frame < 2; // bow release and follow-through
    }
    let hold = if unit.look == UnitLook::Era(4) {
        attack.frames as f32 / 4.
    } else {
        1. // Dragoon muzzle flash
    };
    unit.anim == CitizenAnim::Attack && (unit.clock + dt) * attack.fps < hold
}

/// A skirmisher can be both moving and in range. The mount and its
/// weapon share one sheet, so keep the aim and run the legs or wheels
/// backwards when moving away. A stationary unit uses the attack sheet.
pub(super) fn mounted_step(unit: &CitizenVisual, travel: Travel, along_aim: f32) -> Option<f32> {
    match travel {
        Travel::Moved { distance, .. } => Some(distance.copysign(along_aim)),
        // A pause or a short gap in interpolation must not switch back
        // to the attack pose. Hold the last step without adding distance.
        _ if unit.anim == CitizenAnim::Walk && unit.still_for < 0.075 => Some(0.),
        _ => None,
    }
}

/// The Scout's long stride covers 9.3 world pixels per side-on pose.
/// While the foot supports the body, take up a third of the distance
/// between the displayed pose and the interpolated ground point. Locking
/// the entire foot would make the torso stop and jump on every pose.
pub(super) fn scout_stance(phase: f32, heading: f32, sheet: &SheetAnim) -> Vec2 {
    let Some(stride) = sheet.stride else {
        return Vec2::ZERO;
    };
    let frames = sheet.frames as f32;
    let pose = phase * frames;
    let nearest = pose.round();
    // Scout in medieval_people.py preserves the runner's support distance.
    let supported = (nearest / frames % 0.5) * stride <= 0.233 * 2.25;
    if !supported {
        return Vec2::ZERO;
    }
    Vec2::from_angle(heading) * ((nearest - pose) * stride / frames / 3.)
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::dev_capture::scene_piece;
    use crate::render::{load_art_assets, Need};
    use shared::{CombatState, WorldSnapshot};
    use CitizenAnim::{Attack, Idle, Walk};

    // Sample the actual client with the shipped clips marked as loaded.
    struct Run {
        art: ArtAssets,
        world: World,
        sprite: Entity,
        visual: CitizenVisual,
        session: SimSession,
        now: WorldSnapshot,
        fog: Option<FogOfWar>,
    }

    impl Run {
        fn new(kind: UnitType, era: u8) -> Self {
            Self::with_look(kind, UnitLook::Era(era))
        }

        fn with_look(kind: UnitType, look: UnitLook) -> Self {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
                .init_asset::<Image>()
                .add_systems(Startup, load_art_assets);
            app.update();
            let culture = Culture::European;
            let mut art = app.world_mut().remove_resource::<ArtAssets>().unwrap();
            let server = app.world().resource::<AssetServer>();
            let need = Need::Unit(kind, culture, look);
            art.load_now(&[need].into(), server, &mut Assets::default());
            for anim in [Idle, Walk, Attack] {
                let layers = art
                    .unit(kind, culture, look)
                    .unwrap()
                    .anim(anim)
                    .layers
                    .clone();
                art.arrive(&layers);
            }

            let mut world = World::new();
            let sprite = world.spawn(Sprite::default()).id();
            let mut now = WorldSnapshot::new(10);
            let mut actor = scene_piece(EntityId(1), PlayerId(1), EntityType::Unit(kind), 0., 0.);
            if kind == UnitType::MountedArcher {
                actor.combat = Some(CombatState {
                    target: EntityId(2),
                    strikes: 1,
                    in_range: true,
                });
            }
            now.entities = vec![
                actor,
                scene_piece(
                    EntityId(2),
                    PlayerId(2),
                    EntityType::Unit(UnitType::Infantry),
                    2.,
                    -2.,
                ),
            ];
            let mut previous = now.clone();
            previous.tick -= 1;
            let session = SimSession {
                previous: Some(previous),
                tick_rate: 20,
                ..default()
            };
            let visual = CitizenVisual {
                kind,
                anim: Idle,
                direction: 0,
                heading: 0.,
                turn_heading: 0.,
                bins: 8,
                gait: 0.,
                settle: 0.,
                work_entry: default(),
                job: None,
                clock: 0.,
                last_grid: Vec2::ZERO,
                doorstep: Vec2::ZERO,
                stance: Vec2::ZERO,
                still_for: 1.,
                pace: 0.,
                culture,
                look,
                next_look: None,
                held: false,
                attacks: default(),
                reaction: combat_motion::Reaction::new(None),
            };
            Self {
                art,
                world,
                sprite,
                visual,
                session,
                now,
                fog: None,
            }
        }

        fn draw(&mut self, sample: u64, distance: f32, dt: f32) -> (CitizenAnim, usize) {
            self.session.alpha = (sample % 3) as f32 / 3.;
            self.now.tick = 10 + sample / 3;
            let shown = Vec2::new(1., -1.).normalize() * distance;
            self.now.entities[0].position = [shown.x, 0., shown.y];
            if let Some(target) = self.now.entities.get_mut(1) {
                target.position = [shown.x + 2., 0., shown.y - 2.];
            }
            let battle = strikes::View {
                session: &self.session,
                current: &self.now,
                fog: self.fog.as_ref(),
                viewer: PlayerId(1),
            };
            let mut query = self.world.query::<(&mut Sprite, &mut Anchor)>();
            let (mut sprite, anchor) = query.get_mut(&mut self.world, self.sprite).unwrap();
            animate_citizen(
                &mut self.visual,
                (sprite.reborrow(), anchor),
                &self.art,
                &self.now.entities[0],
                (shown, false, None, &battle, true),
                Idle,
                None,
                dt,
            );
            let sheet = self.visual.sheet(&self.art).unwrap();
            let index = sprite.texture_atlas.as_ref().unwrap().index;
            assert_eq!(index / sheet.frames, self.visual.direction);
            (self.visual.anim, index % sheet.frames)
        }
    }

    #[test]
    fn every_heavy_gun_finishes_its_killing_shot_then_idles() {
        use shared::SignatureArt::{Churchill, Type63, K9, T34};
        use UnitLook::{Era, Signature};
        use UnitType::{Catapult, Cavalry, MountedArcher, Trebuchet};

        for (kind, look) in [
            (Catapult, Era(2)),
            (Catapult, Era(3)),
            (Catapult, Era(4)),
            (Catapult, Signature(Type63)),
            (Trebuchet, Era(3)),
            (Trebuchet, Era(4)),
            (Trebuchet, Signature(K9)),
            (Cavalry, Era(4)),
            (Cavalry, Signature(Churchill)),
            (Cavalry, Signature(T34)),
            (MountedArcher, Era(4)),
        ] {
            let mut run = Run::with_look(kind, look);
            let shot = run.visual.looks(&run.art).unwrap().anim(Attack);
            let frames = shot.frames;
            let dt = 1. / 60.;
            let strike = CombatState {
                target: EntityId(2),
                strikes: 1,
                in_range: true,
            };
            // The victim is present in the previous snapshot only.
            run.now.entities.pop();
            run.now.entities[0].combat = Some(strike);
            assert_eq!(run.draw(0, 0., dt), (Attack, 0), "{look:?}");
            run.now.entities[0].combat = None;
            let mut poses = vec![0];
            for sample in 1..=72 {
                let (anim, frame) = run.draw(sample, 0., dt);
                if anim == Idle {
                    break;
                }
                assert_eq!(anim, Attack);
                assert_eq!(run.visual.direction, 7);
                if poses.last() != Some(&frame) {
                    poses.push(frame);
                }
            }
            assert_eq!(poses, (0..frames).collect::<Vec<_>>(), "{look:?}");
            assert_eq!(run.visual.anim, Idle);
            // A new target during the cooldown cannot start another shot.
            let mut other = run.session.previous.as_ref().unwrap().entities[1].clone();
            other.id = EntityId(3);
            run.now.entities[0].combat = Some(CombatState {
                target: other.id,
                ..strike
            });
            run.now.entities.push(other);
            assert_eq!(run.draw(73, 0., dt).0, Idle);
        }
    }

    #[test]
    fn a_tank_recovers_a_missed_kill_once_but_a_move_takes_over() {
        let mut run = Run::new(UnitType::Cavalry, 4);
        let aimed = CombatState {
            target: EntityId(2),
            strikes: 0,
            in_range: true,
        };
        run.now.entities[0].combat = Some(aimed);
        assert_eq!(run.draw(0, 0., 0.05).0, Idle);
        let before = run.session.previous.as_mut().unwrap();
        before.tick = 11;
        before.entities.pop();
        before.entities[0].combat = Some(CombatState {
            strikes: 1,
            ..aimed
        });
        run.now.entities.pop();
        run.now.entities[0].combat = None;
        assert_eq!(run.draw(6, 0., 0.1), (Attack, 0));
        assert_eq!(run.draw(9, 0., 0.05), (Attack, 1));
        assert_eq!(run.draw(12, 0.1, 0.05).0, Walk);
        assert!(!run.visual.attacks.active());
    }

    #[test]
    fn a_hidden_kill_or_load_cannot_replay_a_flash() {
        let mut run = Run::new(UnitType::MountedArcher, 4);
        let victim = run.now.entities.pop().unwrap();
        run.fog = Some(FogOfWar::new(8, default(), default()));
        assert_eq!(run.draw(0, 0., 0.05).0, Idle);
        run.fog = None;
        assert_eq!(run.draw(3, 0., 0.05).0, Idle);
        run.now.entities.push(victim);
        run.now.entities[0].combat.as_mut().unwrap().strikes += 1;
        run.session.previous = Some(run.now.clone());
        assert_eq!(run.draw(3, 0., 0.05).0, Idle);
        assert_eq!(run.draw(6, 0., 0.05).0, Idle);
    }

    #[test]
    fn a_reversing_car_finishes_its_burst_after_losing_the_target() {
        let mut run = Run::new(UnitType::MountedArcher, 4);
        let dt = 1. / 15.;
        assert_eq!(run.draw(0, 0., dt), (Attack, 0));
        let aim = run.visual.direction;
        run.now.entities[0].combat = None;
        assert_eq!(run.draw(4, -0.2, dt), (Attack, 1));
        assert_eq!(run.draw(8, -0.4, dt), (Attack, 2));
        assert_eq!(run.visual.direction, aim);
        assert_eq!(run.draw(12, -0.6, dt).0, Walk);
    }

    #[test]
    fn retreat_tracks_the_target_and_preserves_each_release_and_burst() {
        let dt = 1. / 60.;
        for era in 1..=4 {
            let mut run = Run::new(UnitType::MountedArcher, era);
            let walk = run.visual.looks(&run.art).unwrap().anim(Walk);
            let frames = walk.frames;
            let stride = walk
                .stride
                .unwrap_or(WALK_CYCLE_SPEED * frames as f32 / walk.fps);
            let mut last = None;
            let mut steps = 0;
            // 33 ticks between shots. Ride off for part of the reload,
            // then stand in range while preparing the next shot.
            for sample in 0..=99 {
                if sample == 99 {
                    run.now.entities[0].combat.as_mut().unwrap().strikes += 1;
                }
                let distance = -(sample.clamp(3, 81) as f32 - 3.) * 3.2 * dt;
                let (anim, frame) = run.draw(sample, distance, dt);
                if sample == 0 || sample == 99 {
                    assert_eq!((anim, frame), (Attack, 0));
                } else if era == 4 && (4..=9).contains(&sample) {
                    // The second flash is on pose two, between the two kicks.
                    assert_eq!((anim, frame), (Attack, (sample * 24 / 60) as usize));
                } else if (12..=81).contains(&sample) {
                    assert_eq!(anim, Walk);
                    assert_eq!(run.visual.direction, 14);
                    if let Some(previous) = last {
                        let advanced = (previous + frames - frame) % frames;
                        assert!(advanced <= 1, "reversed or skipped at {era}/{sample}");
                        steps += advanced;
                    }
                    last = Some(frame);
                    if sample == 45 {
                        assert_eq!(run.draw(sample, distance, 0.), (anim, frame));
                    }
                } else if sample == 95 && era == 4 {
                    assert_eq!(anim, Idle);
                } else if sample == 95 {
                    let attack = run.visual.looks(&run.art).unwrap().anim(Attack);
                    assert_eq!((anim, frame), (Attack, attack.frames - 1));
                }
            }
            let expected = (81. - 12.) * 3.2 * dt / stride * frames as f32;
            assert!((steps as f32 - expected).abs() < 1., "era {era}");
        }
    }

    #[test]
    fn a_rider_braces_without_restarting_the_stride_or_tipping_a_vehicle() {
        use shared::SignatureArt::{Churchill, Gendarme, T34};
        use UnitLook::{Era, Signature};
        use UnitType::{Cavalry, MountedArcher};
        for (kind, look, rider) in [
            (Cavalry, Era(1), true),
            (Cavalry, Signature(Gendarme), true),
            (MountedArcher, Era(2), true),
            (MountedArcher, Era(3), true),
            (MountedArcher, Era(1), false),
            (MountedArcher, Era(4), false),
            (Cavalry, Era(4), false),
            (Cavalry, Signature(Churchill), false),
            (Cavalry, Signature(T34), false),
        ] {
            let mut run = Run::with_look(kind, look);
            run.visual.anim = Walk;
            run.visual.gait = 0.37;
            let mut sample = |hp, dt| {
                let actor = &mut run.now.entities[0];
                actor.health = Some((hp, 100));
                let transform = run.world.get_mut::<Transform>(run.sprite).unwrap();
                run.visual.react(transform, actor, &run.art, true, true, dt);
                assert_eq!(run.visual.anim, Walk);
                assert_eq!(run.visual.gait, 0.37);
                let at = *run.world.get::<Transform>(run.sprite).unwrap();
                assert_eq!(at.translation, Vec3::ZERO);
                at
            };
            sample(100, 0.);
            sample(95, 0.05);
            let hit = sample(95, 0.065);
            assert_eq!(hit.scale.y < 0.97, rider, "{look:?}");
            assert_eq!(hit.rotation != Quat::IDENTITY, rider);
            assert_eq!(sample(95, 0.), hit);
            assert_eq!(sample(95, 0.195).scale.y > 1., rider);
            assert_eq!(sample(95, 0.14), Transform::IDENTITY);
        }
    }

    #[test]
    fn a_volley_holds_one_reaction_and_concealment_cancels_it() {
        let mut run = Run::new(UnitType::Infantry, 1);
        let a = run.world.spawn_empty().id();
        let b = run.world.spawn_empty().id();
        let sample = |run: &mut Run, hp, visible, dt| {
            let actor = &mut run.now.entities[0];
            actor.health = Some((hp, 100));
            let transform = run.world.get_mut::<Transform>(run.sprite).unwrap();
            run.visual
                .react(transform, actor, &run.art, visible, true, dt);
            run.world.get::<Transform>(run.sprite).unwrap().scale.y
        };
        sample(&mut run, 100, true, 0.05);
        assert!(!run.visual.wait_for_impact(a));
        sample(&mut run, 90, true, 0.05);
        assert!(run.visual.wait_for_impact(a));
        assert!(!run.visual.wait_for_impact(b));
        run.visual.impact(b, true);
        assert_eq!(sample(&mut run, 85, true, 0.065), 1.);
        sample(&mut run, 85, false, 0.05);
        run.visual.impact(a, true);
        assert_eq!(sample(&mut run, 85, true, 0.065), 1.);
        sample(&mut run, 80, true, 0.05);
        assert!(run.visual.wait_for_impact(b));
        run.visual.impact(b, false);
        assert_eq!(sample(&mut run, 80, true, 0.065), 1.);
    }

    #[test]
    fn a_marching_about_face_passes_through_intermediate_headings() {
        for (kind, era, seconds) in [
            (UnitType::Infantry, 2, 0.16),
            (UnitType::Cavalry, 2, 0.20),
            (UnitType::Cavalry, 4, 0.24),
        ] {
            let mut run = Run::new(kind, era);
            let dt = 1. / 60.;
            for i in 0..20 {
                run.draw(i, i as f32 * 0.04, dt);
            }
            assert_eq!(run.visual.direction, 14);
            let mut last = 14;
            for i in 1..=16 {
                let distance = (19 - i) as f32 * 0.04;
                assert_eq!(run.draw(19 + i, distance, dt).0, Walk);
                let row = run.visual.direction;
                assert!(row.abs_diff(last) <= 1 || row.abs_diff(last) == 15);
                let remaining =
                    locomotion::angle_delta(run.visual.turn_heading, run.visual.heading).abs();
                let expected = std::f32::consts::PI * (1. - i as f32 * dt / seconds).max(0.);
                assert!((remaining - expected).abs() < 0.001);
                if i == 4 {
                    let held = run.visual.turn_heading;
                    run.draw(19 + i, distance, 0.);
                    assert_eq!(held, run.visual.turn_heading);
                }
                last = row;
            }
            assert_eq!(last, 6);
        }
    }

    #[test]
    fn a_pivot_across_zero_takes_the_short_arc_at_any_refresh_rate() {
        let mut run = Run::new(UnitType::Cavalry, 2);
        for fps in [30, 60, 120] {
            run.visual.turn_heading = 315_f32.to_radians();
            run.visual.heading = 45_f32.to_radians();
            for _ in 0..fps / 15 {
                run.visual.turn_heading = land_motion::turn(&run.visual, 1. / fps as f32);
            }
            assert!((run.visual.turn_heading.to_degrees() - 15.).abs() < 0.001);
        }
    }

    #[test]
    fn a_side_on_scout_limits_slide_during_support_and_removes_the_offset_in_flight() {
        let mut run = Run::new(UnitType::Scout, 2);
        let dt = 1. / 60.;
        let mut feet = vec![];
        for sample in 0..=53 {
            let distance = (sample.min(47) as f32 + 1.) * 4.125 * dt;
            let (anim, frame) = run.draw(sample, distance, dt);
            let shift = run.visual.stance;
            let offset = grid_to_screen(shift.x, shift.y);
            assert!(offset.length() < 1.6);
            if sample <= 47 {
                assert_eq!(anim, Walk);
                assert_eq!(frame, ((sample + 1) / 3) as usize % 16);
                if frame % 8 > 2 {
                    assert_eq!(shift, Vec2::ZERO);
                }
                if (2..=4).contains(&sample) {
                    let at = run.visual.last_grid + shift;
                    feet.push(grid_to_screen(at.x, at.y).x);
                }
            } else if anim == Idle {
                assert_eq!(shift, Vec2::ZERO);
            }
        }
        assert_eq!(run.visual.anim, Idle);
        // One held contact used to travel 6.22 world pixels. Keep the
        // body moving between poses with a smaller shift at the boot.
        assert!(feet[0] < feet[1] && feet[1] < feet[2]);
        assert!((4.1..4.2).contains(&(feet[2] - feet[0])));
    }
}
