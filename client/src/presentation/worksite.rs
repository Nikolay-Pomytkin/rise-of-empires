//! A work sound comes from crossing a contact pose, never from a task order.
//! The mixer decides which blows are heard. The smaller visual accents have
//! their own limit, independent of combat and including deferred spawns.

use super::{
    axe_impact, depth, effect_step, entity_of, grid_to_screen, strikes, CitizenAnim, CitizenVisual,
    Cue, GameState, NodeVisual, NodeVisuals, PresentationHud, SimSession, SimVisual, UnitLook,
    AXE_CYCLE, AXE_POSES, DOUBLE_START,
};
use crate::arrows::{atlas, projectile, Clip, Missile};
use crate::render::pictures::{Cover, Covers};
use crate::render::CitizenArt;
use crate::sound::WorldSound;
use bevy::{ecs::system::NonSend, prelude::*, sprite::Anchor};
use shared::{CitizenActivity, EntityId, EntitySnapshot, ResourceType};
use std::collections::HashMap;

const LIMIT: usize = 32;
const STROKE: usize = 18;
const CLEARING: usize = DOUBLE_START + 10;
const SHUDDER_SECONDS: f32 = 0.32;

/// The *same* job must be visible on both sides of a strike. A new tree
/// in the same camp, even on the same sheet, is a fresh start.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Job {
    site: EntityId,
    target: Vec2,
    anim: CitizenAnim,
    era: u8,
    jumps: Option<u32>,
}

impl Job {
    pub(super) fn shown(
        actor: &CitizenVisual,
        entity: &EntitySnapshot,
        looks: &CitizenArt,
        view: &strikes::View,
    ) -> Option<Self> {
        let task = entity.citizen.as_ref()?;
        let UnitLook::Era(era) = actor.look else {
            return None;
        };
        let anim = actor.anim;
        let frames = match (anim, task.activity) {
            (CitizenAnim::Chop, CitizenActivity::Working) if era <= 2 => AXE_POSES,
            (CitizenAnim::Mine, CitizenActivity::Working)
            | (CitizenAnim::Hammer, CitizenActivity::Building) => STROKE,
            _ => return None,
        };
        // A borrowed sheet may have exactly the same number of frames.
        let own = looks.anim(anim);
        if actor.held
            || actor.next_look.is_some()
            || !looks.has(anim)
            || !own.here
            || own.frames != frames
        {
            return None;
        }
        let target = Vec2::from(task.facing?);
        if view
            .fog
            .is_some_and(|fog| !fog.shows(view.viewer, entity.owner, target.x, target.y))
        {
            return None;
        }
        Some(Self {
            site: task.building?,
            target,
            anim,
            era,
            jumps: view.session.watching.as_ref().map(|p| p.jumps),
        })
    }

    pub(super) fn impact(self, before: usize, after: usize) -> Option<Impact> {
        // woodcutting.py: the short cut is pose 26 in the atlas, ten
        // steps into the double. The sound already includes that second hit.
        if self.anim == CitizenAnim::Chop {
            let phase = after % AXE_CYCLE;
            if phase >= CLEARING && after.saturating_sub(before) > phase - CLEARING {
                return Some(Impact::Leaves);
            }
            return axe_impact(before, after).map(Impact::Sound);
        }
        // models.py puts both the pick point and hammer head down at t=0.
        // The drill steel, breaker and nailer also contact at zero. They
        // have their own baked debris, so only the early pick adds dust.
        if before / STROKE >= after / STROKE {
            return None;
        }
        Some(match self.anim {
            CitizenAnim::Hammer => Impact::Sound(Cue::Build),
            CitizenAnim::Mine if self.era <= 2 => Impact::Pick,
            CitizenAnim::Mine => Impact::Sound(Cue::Pick),
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Impact {
    Sound(Cue),
    Leaves,
    Pick,
}

/// models.py: MINE_HIT + rotated MINE_TIP, at the citizen's 0.85 scale.
/// Project its 0.223 tile height as well as its reach in the displayed row.
fn pick_point(heading: f32) -> Vec2 {
    let forward = Vec2::from_angle(heading);
    let point = forward * 0.57 - forward.perp() * 0.046;
    grid_to_screen(point.x, point.y) + Vec2::Y * 8.74
}

impl Impact {
    pub(super) fn show(
        self,
        commands: &mut Commands,
        hud: &PresentationHud,
        count: &mut usize,
        root: Entity,
        actor: &CitizenVisual,
        position: Vec2,
    ) {
        let Some(job) = actor.job else { return };
        if hud.in_view.get(root).is_ok_and(|v| !v.get()) {
            return;
        }
        let cue = match self {
            Self::Sound(cue) => Some(cue),
            Self::Pick => Some(Cue::Pick),
            Self::Leaves => None,
        };
        if let Some(cue) = cue {
            commands.write_message(WorldSound { cue, position });
        }
        if job.anim == CitizenAnim::Chop {
            let leaves = self == Self::Leaves && *count + 2 <= LIMIT;
            if leaves {
                *count += 2;
            }
            commands.entity(root).insert(Cut { leaves });
            return;
        }
        let Some(server) = hud.server.as_deref() else {
            return;
        };
        if self == Self::Pick && *count < LIMIT {
            *count += 1;
            let tip = pick_point(actor.displayed_heading());
            commands.spawn((
                ChildOf(root),
                Mote {
                    job,
                    age: 0.,
                    leaf: None,
                },
                Sprite {
                    image: atlas(server),
                    rect: Clip::Chip.frame(0.),
                    color: Color::srgba(0.76, 0.85, 1., 0.82),
                    custom_size: Some(Vec2::splat(24.)),
                    ..default()
                },
                Anchor(Vec2::new(0., -0.2)),
                Transform::from_translation(tip.extend(0.0001)),
            ));
        }
    }
}

/// Only on the frame the blade lands. The camp claims a few trees and
/// the worker faces the exact grid position of the one being worked.
#[derive(Component)]
#[component(storage = "SparseSet")]
pub(super) struct Cut {
    leaves: bool,
}

impl Job {
    fn tree(self, session: &SimSession, drawn: &NodeVisuals) -> Option<Entity> {
        let camp = entity_of(session.current.as_ref()?, self.site)?;
        let info = session.info.as_ref()?;
        let claims = &camp.workplace.as_ref()?.nodes;
        let tree = claims.iter().find_map(|&id| {
            let node = info.node(id)?;
            let at = Vec2::new(node.position[0], node.position[2]);
            (node.resource == ResourceType::Wood && self.target == at).then_some(id)
        })?;
        drawn.roots.get(&tree).copied()
    }
}

pub(super) struct Shudder {
    worker: Entity,
    job: Job,
    rest: Quat,
    side: f32,
    age: f32,
}

impl Shudder {
    /// Pivot at the trunk. Even a slow frame shows the first kick.
    fn rotation(&self) -> Quat {
        let t = self.age / SHUDDER_SECONDS;
        let turn = 0.022 * self.side * (3. * std::f32::consts::PI * t).cos() * (1. - t) * (1. - t);
        self.rest * Quat::from_rotation_z(turn)
    }
}

/// The pick box excludes the cast shadow. Check a few nearby points on
/// either side of the crown because some trees have gaps between branches.
fn branch(pick: Rect, size: Vec2, anchor: Anchor, cover: &Cover, side: f32) -> Option<Vec2> {
    for down in [0., 0.06, -0.06, 0.12] {
        for spread in [0.16, 0.11, 0.21, 0.06] {
            let fraction = Vec2::new(0.5 + side * spread, 0.7 + side * 0.05 - down);
            let point = pick.min + pick.size() * fraction;
            let n = point / size + anchor.as_vec();
            if cover.hides(Vec2::new(n.x + 0.5, 0.5 - n.y)) {
                return Some(point);
            }
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shake(
    mut commands: Commands,
    session: NonSend<SimSession>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    nodes: Res<NodeVisuals>,
    covers: Res<Covers>,
    server: Res<AssetServer>,
    cuts: Query<(Entity, &Cut)>,
    workers: Query<(&CitizenVisual, &Transform), Without<NodeVisual>>,
    mut trees: Query<(&SimVisual, &Sprite, &Anchor, &mut Transform), With<NodeVisual>>,
    mut active: Local<HashMap<Entity, Shudder>>,
) {
    let dt = effect_step(state.get(), &session, time.delta_secs());
    active.retain(|&tree, hit| {
        let Ok((visual, _, _, mut at)) = trees.get_mut(tree) else {
            return false;
        };
        hit.age += dt;
        let live = hit.age < SHUDDER_SECONDS
            && visual.revealed
            && workers
                .get(hit.worker)
                .is_ok_and(|(actor, _)| actor.job == Some(hit.job));
        let rotation = if live { hit.rotation() } else { hit.rest };
        if at.rotation != rotation {
            at.rotation = rotation;
        }
        live
    });
    for (worker, cut) in &cuts {
        commands.entity(worker).remove::<Cut>();
        let Ok((actor, feet)) = workers.get(worker) else {
            continue;
        };
        let Some(job) = actor.job else { continue };
        let Some(tree) = job.tree(&session, &nodes) else {
            continue;
        };
        let Ok((visual, sprite, anchor, mut at)) = trees.get_mut(tree) else {
            continue;
        };
        if !visual.revealed {
            continue;
        }
        let hit = Shudder {
            worker,
            job,
            rest: active.get(&tree).map_or(at.rotation, |hit| hit.rest),
            side: if feet.translation.x > at.translation.x {
                1.
            } else {
                -1.
            },
            age: 0.,
        };
        at.rotation = hit.rotation();
        active.insert(tree, hit);
        if !cut.leaves {
            continue;
        }
        let masks = covers.read();
        let (Some(cover), Some(size)) = (masks.get(&sprite.image.id()), sprite.custom_size) else {
            continue;
        };
        // Flatten the atlas's little round pebble into a leaf.
        let speck = projectile(&atlas(&server), Missile::Sling);
        for side in [-1., 1.] {
            let Some(point) = branch(visual.pick, size, *anchor, cover, side) else {
                continue;
            };
            let start = at.transform_point(point.extend(0.)).truncate();
            let color = if side < 0. {
                Color::linear_rgb(1.05, 1.85, 0.16)
            } else {
                Color::linear_rgb(1.7, 1.6, 0.22)
            };
            commands.spawn((
                ChildOf(worker),
                Mote {
                    job,
                    age: 0.,
                    leaf: Some((start, side)),
                },
                Sprite {
                    color,
                    custom_size: Some(Vec2::new(5.5, 2.8)),
                    ..speck.clone()
                },
                Transform::default(),
            ));
        }
    }
}

#[derive(Component)]
pub(super) struct Mote {
    job: Job,
    age: f32,
    leaf: Option<(Vec2, f32)>,
}

impl Mote {
    fn advance(&mut self, dt: f32, sprite: &mut Sprite, at: &mut Transform) -> bool {
        self.age += dt;
        if let Some((branch, side)) = self.leaf {
            let t = self.age / (0.83 + 0.08 * side);
            if t >= 1. {
                return false;
            }
            let turn = 10. * t + side;
            let x = side * (16. * t + 3. * (turn.sin() - side.sin()));
            let y = 6. * t - 40. * t * t;
            at.translation = (branch + Vec2::new(x, y)).extend(depth(self.job.target) + 0.0002);
            at.rotation = Quat::from_rotation_z(side * (0.7 + turn.sin()));
            at.scale.y = 0.25 + 0.75 * turn.cos().abs();
            sprite.color.set_alpha(((1. - t) * 3.).min(1.));
        } else {
            let Some(frame) = Clip::Chip.frame(self.age) else {
                return false;
            };
            sprite.rect = Some(frame);
        }
        true
    }
}

pub(super) fn finish(
    mut commands: Commands,
    session: NonSend<SimSession>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    actors: Query<(&CitizenVisual, &Transform), Without<Mote>>,
    mut motes: Query<(Entity, &ChildOf, &mut Mote, &mut Sprite, &mut Transform)>,
) {
    let dt = effect_step(state.get(), &session, time.delta_secs());
    for (id, parent, mut mote, mut sprite, mut at) in &mut motes {
        // The strike was drawn this frame, including at low frame rates.
        let step = if mote.is_added() { 0. } else { dt };
        let Ok((actor, feet)) = actors.get(parent.parent()) else {
            commands.entity(id).despawn();
            continue;
        };
        if actor.job != Some(mote.job) || !mote.advance(step, &mut sprite, &mut at) {
            commands.entity(id).despawn();
        } else if mote.leaf.is_some() {
            // Share the worker's visibility and lifetime, but fall from the
            // branch in world space even when the worker shifts their feet.
            at.translation = feet
                .compute_affine()
                .inverse()
                .transform_point3(at.translation);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CitizenAnim::{Chop, Hammer, Mine};
    use Impact::{Leaves, Pick, Sound};

    fn job(anim: CitizenAnim, era: u8) -> Job {
        Job {
            anim,
            era,
            target: Vec2::X,
            site: EntityId(5),
            jumps: None,
        }
    }

    #[test]
    fn a_clearing_cut_shakes_loose_leaves_without_a_second_cue() {
        let axe = job(Chop, 1);
        let cycle: Vec<_> = (1..=72)
            .filter_map(|n| axe.impact(n - 1, n).map(|hit| (n, hit)))
            .collect();
        assert_eq!(
            cycle,
            [
                (16, Sound(Cue::Chop)),
                (32, Sound(Cue::Chop)),
                (48, Sound(Cue::DoubleChop)),
                (58, Leaves),
                (72, Sound(Cue::Chop)),
            ]
        );
        assert_eq!(super::super::axe_pose(58), 26);
        assert_eq!(axe.impact(129, 131), Some(Leaves));
        assert_eq!(axe.impact(58, 58), None);
        assert_eq!(axe.impact(58, 61), None);
    }

    #[test]
    fn one_contact_per_stroke_even_when_a_frame_is_dropped() {
        for era in 1..=4 {
            for (anim, expected) in [
                (Hammer, Sound(Cue::Build)),
                (Mine, if era <= 2 { Pick } else { Sound(Cue::Pick) }),
            ] {
                let tool = job(anim, era);
                assert_eq!(tool.impact(16, 17), None);
                assert_eq!(tool.impact(17, 19), Some(expected));
                assert_eq!(tool.impact(18, 18), None);
                assert_eq!(tool.impact(18, 35), None);
                assert_eq!(tool.impact(35, 36), Some(expected));
            }
        }
    }

    #[test]
    fn leaves_only_start_on_solid_parts_of_the_crown() {
        let pick = Rect::new(-50., 0., 50., 100.);
        let size = Vec2::splat(100.);
        let anchor = Anchor::BOTTOM_CENTER;
        // Only the left half is opaque.
        let cover = Cover::of(&[0, 0, 0, 255, 0, 0, 0, 0], UVec2::new(2, 1));
        let start = branch(pick, size, anchor, &cover, -1.).unwrap();
        assert!(start.distance(Vec2::new(-16., 65.)) < 0.001);
        assert_eq!(branch(pick, size, anchor, &cover, 1.), None);
    }

    #[test]
    fn motes_hold_at_pause_and_clear_before_the_next_stroke() {
        for leaf in [None, Some((Vec2::Y * 65., -1.)), Some((Vec2::Y * 75., 1.))] {
            let mut mote = Mote {
                age: 0.,
                leaf,
                job: job(if leaf.is_some() { Chop } else { Mine }, 2),
            };
            let mut sprite = Sprite::default();
            let mut at = Transform::default();
            assert!(mote.advance(0.15, &mut sprite, &mut at));
            let paused = (at, sprite.rect, sprite.color);
            assert!(mote.advance(0., &mut sprite, &mut at));
            assert_eq!((at, sprite.rect, sprite.color), paused);
            let rest = if leaf.is_some() { 0.8 } else { 0.2 };
            assert!(!mote.advance(rest, &mut sprite, &mut at));
        }
    }
}
