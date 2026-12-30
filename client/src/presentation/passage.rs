//! Keep an occupied building's hidden centre out of visible paths. At the
//! shore the incoming unit owns the orders and selection throughout. The last
//! footfall or hull is briefly left behind at the waterline.

use super::{
    locomotion, team_layer_sprite, team_tint, CitizenVisual, SimVisual, TeamLayer, VisualLink,
};
use crate::game_state::GameState;
use crate::iso::grid_to_screen;
use crate::render::{ArtAssets, CitizenAnim, CoastField};
use crate::session::SimSession;
use bevy::{ecs::system::NonSend, prelude::*, sprite::Anchor};
use shared::EntitySnapshot;

/// The building position only tells us which way to face coming out.
pub(super) fn unit_grid(
    previous: Option<&EntitySnapshot>,
    grid: Vec2,
    alpha: f32,
) -> (Vec2, Option<Vec2>) {
    let Some(old) = previous else {
        return (grid, None);
    };
    let at = Vec2::new(old.position[0], old.position[2]);
    if old.inside.is_some() {
        (grid, Some(at))
    } else {
        (at.lerp(grid, alpha), None)
    }
}

fn step_back(door: Vec2, grid: Vec2) -> Vec2 {
    let back = (door - grid).normalize_or_zero() * 0.4;
    // Confine a step to the assigned exit cell, even when the next
    // building, the bank or a cliff is up against the wall.
    let centre = (grid + Vec2::splat(0.5)).floor();
    (grid + back).clamp(centre - 0.499, centre + 0.499) - grid
}

pub(super) fn emerge(actor: &mut CitizenVisual, door: Option<Vec2>, grid: Vec2, dt: f32) -> Vec2 {
    if let Some(door) = door {
        actor.doorstep = step_back(door, grid);
        actor.last_grid = grid + actor.doorstep;
        actor.stance = Vec2::ZERO;
        actor.pace = 0.;
        actor.gait = locomotion::nearest_plant(actor.gait);
    }
    if actor.doorstep != Vec2::ZERO {
        actor.doorstep = actor.doorstep.move_towards(Vec2::ZERO, 2. * dt);
        return grid + actor.doorstep;
    }
    grid
}

/// Project the bow splash onto the painted coast close to the tile edge.
/// Only sampled once per crossing. A grazing path may miss the surf.
fn waterline(coast: &CoastField, at: Vec2, seaward: Vec2) -> Option<Vec2> {
    let (mut sand, mut sea) = (at - 0.55 * seaward, at + 0.55 * seaward);
    if coast.coverage(sand) < 0.5 || coast.coverage(sea) > 0.5 {
        return None;
    }
    for _ in 0..5 {
        let mid = (sand + sea) * 0.5;
        if coast.coverage(mid) > 0.5 {
            sand = mid;
        } else {
            sea = mid;
        }
    }
    Some(sea)
}

pub(super) struct Crossing {
    body: Sprite,
    team: Option<Handle<Image>>,
    anchor: Anchor,
    seaward: Vec2,
    launching: bool,
}

impl Crossing {
    pub(super) fn begin(
        actor: &CitizenVisual,
        sprite: &Sprite,
        anchor: Anchor,
        art: &ArtAssets,
        grid: Vec2,
        wet: bool,
        dt: f32,
    ) -> Option<Self> {
        if actor.afloat() == wet
            || super::watercraft(actor.kind)
            || actor.held
            || sprite.color.alpha() < 1.
        {
            return None;
        }
        let travel = grid - actor.last_grid;
        if !matches!(
            locomotion::classify_travel(travel, dt),
            locomotion::Travel::Moved { .. }
        ) {
            return None;
        }
        let looks = actor.looks(art)?;
        let required = if wet {
            CitizenAnim::Row
        } else {
            CitizenAnim::Walk
        };
        if !looks.has(required) || !looks.anim(required).here || !looks.anim(actor.anim).here {
            return None;
        }
        Some(Self {
            body: sprite.clone(),
            team: actor.sheet(art)?.layers.team.clone(),
            anchor,
            seaward: if wet { travel } else { -travel }.normalize(),
            launching: wet,
        })
    }

    pub(super) fn show(
        self,
        commands: &mut Commands,
        link: &VisualLink,
        grid: Vec2,
        coast: Option<&CoastField>,
        server: Option<&AssetServer>,
    ) {
        let team = self.team.map(|mask| {
            let tint = team_tint(link.owner);
            commands
                .spawn((
                    TeamLayer { tint },
                    team_layer_sprite(&self.body, mask, tint),
                    self.anchor,
                    Transform::from_xyz(0., 0., 0.00001),
                ))
                .id()
        });
        let mut old = commands.spawn((
            ChildOf(link.root),
            self.body,
            self.anchor,
            Transfer {
                team,
                launching: self.launching,
                grid,
                elapsed: 0.,
            },
        ));
        if let Some(team) = team {
            old.add_child(team);
        }
        if let (Some(server), Some(at)) = (
            server,
            coast.and_then(|field| waterline(field, grid, self.seaward)),
        ) {
            crate::arrows::play_clip(
                commands,
                server,
                (link.owner, at),
                crate::arrows::Clip::Skip,
                52.,
            );
        }
    }
}

#[derive(Component)]
pub(super) struct Transfer {
    team: Option<Entity>,
    launching: bool,
    grid: Vec2,
    elapsed: f32,
}

const SECONDS: f32 = 0.28;

/// One leg steps up as the passenger boards. When disembarking the
/// moving feet take over and the hull coasts to a stop behind them.
fn pose(launching: bool, t: f32, travel: Vec2) -> (Vec2, f32, f32) {
    let blend = t * t * (3. - 2. * t);
    let up = 4. * t * (1. - t);
    let offset = if launching {
        Vec2::Y * (6. * up) - travel * (0.45 * (1. - t))
    } else {
        -travel * (0.5 + 0.5 * t)
    };
    // Keep both silhouettes legible halfway through. The incoming layer
    // reaches full opacity only when the old one has retired, so reversing
    // late in a crossing cannot leave two transfers on the same unit.
    let opacity = |v: f32| v + 0.8 * v * (1. - v);
    (offset, opacity(1. - blend), opacity(blend))
}

pub(super) fn finish(
    mut commands: Commands,
    session: NonSend<SimSession>,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut transfers: Query<(Entity, &ChildOf, &mut Transfer, &mut Transform)>,
    units: Query<(&SimVisual, &CitizenVisual, &Transform), Without<Transfer>>,
    mut sprites: Query<&mut Sprite>,
) {
    if transfers.is_empty() {
        return;
    }
    let dt = super::effect_step(state.get(), &session, time.delta_secs());
    let live = session
        .previous
        .as_ref()
        .is_some_and(|p| p.tick < session.tick());
    for (id, parent, mut pass, mut transform) in &mut transfers {
        let root = parent.parent();
        let Ok((visual, actor, body)) = units.get(root) else {
            commands.entity(id).despawn();
            continue;
        };
        let at = grid_to_screen(pass.grid.x, pass.grid.y);
        let travel = body.translation.truncate() - at;
        pass.elapsed += dt;
        let t = pass.elapsed / SECONDS;
        if !live || !visual.revealed || t >= 1. || actor.afloat() != pass.launching {
            commands.entity(id).despawn();
            if let Ok(mut sprite) = sprites.get_mut(root) {
                sprite.color.set_alpha(1.);
            }
            continue;
        }
        let (offset, old, new) = pose(pass.launching, t, travel);
        transform.translation = offset.extend(if pass.launching { 0.00003 } else { -0.00003 });
        for part in [Some(id), pass.team].into_iter().flatten() {
            if let Ok(mut layer) = sprites.get_mut(part) {
                layer.color.set_alpha(old);
            }
        }
        if let Ok(mut sprite) = sprites.get_mut(root) {
            sprite.color.set_alpha(new);
        }
    }
}
