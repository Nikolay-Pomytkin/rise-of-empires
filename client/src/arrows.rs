//! Arrows in flight: each blow an archer, mounted archer or galley strikes
//! looses one from the shooter to its target.
//!
//! Presentation only. The sim lands a ranged blow the moment it is struck
//! (arrows always hit); a new blow shows as a rise in the shooter's
//! `CombatState::strikes`, and the arrow flies after it.

use std::collections::HashMap;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{EntityId, EntityType};

use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::render::layers;
use crate::session::SimSession;

/// Tiles an arrow covers in a second.
const SPEED: f32 = 18.0;
/// Shortest flight, in seconds, so a close shot is still seen.
const SHORTEST: f32 = 0.15;
/// Shaft size, in world px.
const SHAFT: Vec2 = Vec2::new(16.0, 2.0);
const COLOR: Color = Color::srgb(0.32, 0.22, 0.12);
/// How far above its feet a shooter looses and a target is struck, in world
/// px.
const LOOSE_HEIGHT: f32 = 24.0;
const STRIKE_HEIGHT: f32 = 18.0;

/// One arrow, from `from` to `to` in world px.
#[derive(Component)]
pub struct Arrow {
    from: Vec2,
    to: Vec2,
    age: f32,
    flight: f32,
}

impl Arrow {
    fn new(from: Vec2, to: Vec2, tiles: f32) -> Self {
        Self {
            from,
            to,
            age: 0.0,
            flight: (tiles / SPEED).max(SHORTEST),
        }
    }

    /// Height of the arc at its top, in world px: higher for longer shots.
    fn arc(&self) -> f32 {
        (self.from.distance(self.to) * 0.25).min(40.0)
    }

    /// Where it is, and which way it points, `t` of the way along (0..=1).
    fn at(&self, t: f32) -> (Vec2, f32) {
        let lift = |t: f32| 4.0 * t * (1.0 - t) * self.arc();
        let place = |t: f32| self.from.lerp(self.to, t) + Vec2::Y * lift(t);
        let ahead = place((t + 0.01).min(1.0)) - place((t - 0.01).max(0.0));
        (place(t), ahead.y.atan2(ahead.x))
    }
}

/// Loose an arrow for every new blow by a unit that shoots, where the local
/// player can see either end.
pub fn loose_arrows(
    mut commands: Commands,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    // Blows each ranged unit had struck when last seen fighting (zero for
    // one not yet seen to fight), kept between fights.
    mut seen: Local<HashMap<EntityId, u32>>,
) {
    if *state.get() != GameState::InGame {
        return;
    }
    let (Some(current), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let me = selection.active_player;
    let mut now = HashMap::with_capacity(seen.len());
    for shooter in &current.entities {
        let EntityType::Unit(unit) = shooter.entity_type else {
            continue;
        };
        if !info.unit_def(unit).is_some_and(|def| def.is_ranged()) {
            continue;
        }
        let before = seen.get(&shooter.id).copied();
        let Some(combat) = shooter.combat else {
            now.insert(shooter.id, before.unwrap_or(0));
            continue;
        };
        now.insert(shooter.id, combat.strikes);
        // A shooter first seen mid-fight shows its next blow, not one
        // struck before it came into view.
        if before.is_none_or(|before| before == combat.strikes) {
            continue;
        }
        // A target the blow killed is gone already: it stood where the
        // snapshot before showed it.
        let find = |snapshot: &shared::WorldSnapshot| {
            snapshot
                .entities
                .binary_search_by_key(&combat.target, |e| e.id)
                .ok()
                .map(|index| snapshot.entities[index].clone())
        };
        let Some(target) = find(current).or_else(|| session.previous.as_ref().and_then(find))
        else {
            continue;
        };
        let (from, to) = (
            Vec2::new(shooter.position[0], shooter.position[2]),
            Vec2::new(target.position[0], target.position[2]),
        );
        let shown = |owner, at: Vec2| {
            fog.as_deref()
                .is_none_or(|fog| fog.shows(me, owner, at.x, at.y))
        };
        if !shown(shooter.owner, from) && !shown(target.owner, to) {
            continue;
        }
        let arrow = Arrow::new(
            grid_to_screen(from.x, from.y) + Vec2::Y * LOOSE_HEIGHT,
            grid_to_screen(to.x, to.y) + Vec2::Y * STRIKE_HEIGHT,
            from.distance(to),
        );
        let (place, angle) = arrow.at(0.0);
        commands.spawn((
            Sprite {
                color: COLOR,
                custom_size: Some(SHAFT),
                ..default()
            },
            Transform::from_translation(place.extend(layers::OVERLAY - 0.5))
                .with_rotation(Quat::from_rotation_z(angle)),
            arrow,
        ));
    }
    *seen = now;
}

/// Move arrows along their arcs and remove those that have landed. They
/// hang in the air while the game is paused.
pub fn fly_arrows(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut arrows: Query<(Entity, &mut Arrow, &mut Transform)>,
) {
    if *state.get() != GameState::InGame {
        return;
    }
    for (entity, mut arrow, mut transform) in arrows.iter_mut() {
        arrow.age += time.delta_secs();
        let t = arrow.age / arrow.flight;
        if t >= 1.0 {
            commands.entity(entity).despawn();
            continue;
        }
        let (place, angle) = arrow.at(t);
        transform.translation = place.extend(transform.translation.z);
        transform.rotation = Quat::from_rotation_z(angle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arrow_arcs_from_shooter_to_target() {
        let arrow = Arrow::new(Vec2::ZERO, Vec2::new(100.0, 0.0), 5.0);
        let (start, rising) = arrow.at(0.0);
        let (top, level) = arrow.at(0.5);
        let (end, falling) = arrow.at(1.0);
        assert!(start.distance(Vec2::ZERO) < 0.01);
        assert!(end.distance(Vec2::new(100.0, 0.0)) < 0.01);
        assert!((top.y - arrow.arc()).abs() < 0.01);
        assert!(rising > 0.0 && falling < 0.0 && level.abs() < 0.05);
        assert!((arrow.flight - 5.0 / SPEED).abs() < 1e-6);
    }
}
