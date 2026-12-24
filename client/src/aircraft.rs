//! Aircraft in flight: a squadron is three planes in formation, drawn high
//! over the ground it is really over, with their shadows on that ground. It
//! climbs away from its base and comes down to it, loses a plane for each
//! third of its hit points, and falls out of the sky when it is shot down.
//!
//! The planes are flat stand-ins (`tools/art/placeholders.py`) laid on the
//! grid's plane and turned the way they fly, until their models are made:
//! see "Aircraft" in AGENTS.md. Presentation only.

use std::collections::HashMap;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4};

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{AirState, EntityId, EntitySnapshot, PlayerId, WorldSnapshot};

use crate::game_state::GameState;
use crate::iso::{grid_to_screen, screen_to_grid, TILE_H, TILE_W};
use crate::overlays::{team_layer_sprite, team_tint, TeamLayer};
use crate::presentation::SimVisual;
use crate::render::layers;
use crate::session::SimSession;
use crate::sound::{Cue, WorldSound};

/// How high a squadron flies, in world px above the ground it is over.
pub(crate) const ALTITUDE: f32 = 84.0;
/// How far from its base it is up there, in tiles.
const CLIMB: f32 = 8.0;
/// Planes in a squadron.
const PLANES: usize = 3;
/// Each one's place in the formation, in tiles ahead and to the left of its
/// middle: the leader, and one behind each wing.
pub(crate) const FORMATION: [Vec2; PLANES] = [
    Vec2::new(0.6, 0.0),
    Vec2::new(-0.5, 1.1),
    Vec2::new(-0.5, -1.1),
];
/// A plane's picture, in tiles a side.
const PLANE: f32 = 1.6;
/// What lies flat on the grid's plane, turned an eighth and then scaled by
/// this, is as `grid_to_screen` projects it.
const FLATTEN: Vec3 = Vec3::new(TILE_W * FRAC_1_SQRT_2, TILE_H * FRAC_1_SQRT_2, 1.0);
/// The shadows, under everything that stands on the ground.
const SHADOWS: f32 = layers::GROUND_DECAL + 0.1;
/// Snapshots further apart than this, in ticks, are a jump in time (a
/// replay's), not a fight in which something was shot down.
const JUMP: u64 = 100;

/// The angle to draw something at that flies along `heading` on the grid.
fn drawn_angle(heading: Vec2) -> f32 {
    heading.to_angle() + FRAC_PI_4
}

/// How high a squadron at `grid` flies: up from its base and down to it over
/// the last few tiles, and high everywhere else.
pub(crate) fn height(snapshot: &WorldSnapshot, air: &AirState, grid: Vec2) -> f32 {
    let base = air.base.and_then(|id| find(snapshot, id));
    let away = base.map_or(CLIMB, |base| {
        grid.distance(Vec2::new(base.position[0], base.position[2]))
    });
    let t = (away / CLIMB).clamp(0.0, 1.0);
    ALTITUDE * t * t * (3.0 - 2.0 * t)
}

/// How many of its planes a squadron still has at this share of its health.
fn flying(health: f32) -> usize {
    ((health * PLANES as f32).ceil() as usize).clamp(1, PLANES)
}

fn find(snapshot: &WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    let index = snapshot.entities.binary_search_by_key(&id, |e| e.id).ok()?;
    Some(&snapshot.entities[index])
}

fn health(entity: &EntitySnapshot) -> f32 {
    let (left, most) = entity.health.unwrap_or((1, 1));
    left as f32 / most.max(1) as f32
}

/// The pictures of one tier's planes.
#[derive(Clone)]
struct Look {
    base: Handle<Image>,
    team: Handle<Image>,
}

fn look(server: &AssetServer, tier: u8) -> Look {
    let name = if tier > 1 {
        "squadron_modern"
    } else {
        "squadron_industrial"
    };
    let load = |layer: &str| server.load(format!("sprites/aircraft/{name}_{layer}.png"));
    Look {
        base: load("base"),
        team: load("team"),
    }
}

/// A squadron's root, before its planes are on it.
#[derive(Component)]
pub(crate) struct Unmade;

/// The planes and shadows under a squadron's root.
#[derive(Component)]
pub(crate) struct Squadron {
    tier: u8,
    owner: Option<PlayerId>,
    /// What lies flat on the ground's plane: the planes, lifted off it, and
    /// their shadows on it.
    flat: [Entity; 2],
    /// Under each of those, what turns the way they fly.
    turned: [Entity; 2],
    planes: [[Entity; PLANES]; 2],
    /// How many were flying when last looked at.
    left: usize,
}

/// The root of a squadron's visual: nothing to see itself, at the ground it
/// is over, where its selection ring goes, with the part to click on up
/// where its planes are. And how high the top of that is.
pub(crate) fn spawn_root(
    commands: &mut Commands,
    entity: &EntitySnapshot,
    revealed: bool,
    position: Vec3,
) -> (Entity, f32) {
    let root = commands
        .spawn((
            SimVisual {
                sim_id: entity.id,
                kind: entity.entity_type,
                revealed,
                pick: Rect::from_center_size(Vec2::Y * ALTITUDE, Vec2::new(130.0, 70.0)),
                occludes: false,
            },
            Sprite {
                color: Color::NONE,
                custom_size: Some(Vec2::ONE),
                ..default()
            },
            Transform::from_translation(position),
            Unmade,
        ))
        .id();
    (root, ALTITUDE + 30.0)
}

/// Three planes in their places, or their shadows, turning together on the
/// ground's plane.
fn spawn_formation(
    commands: &mut Commands,
    root: Entity,
    look: &Look,
    owner: Option<PlayerId>,
    depth: f32,
    shadow: bool,
) -> (Entity, Entity, [Entity; PLANES]) {
    let hold = |at: Transform| (at, Visibility::default());
    let flat = commands
        .spawn(hold(
            Transform::from_xyz(0.0, 0.0, depth).with_scale(FLATTEN),
        ))
        .id();
    let turned = commands.spawn(hold(Transform::default())).id();
    let planes = FORMATION.map(|place| {
        let plane = spawn_plane(commands, look, owner, shadow);
        commands
            .entity(plane)
            .insert(Transform::from_translation(place.extend(0.0)));
        plane
    });
    commands.entity(turned).add_children(&planes);
    commands.entity(flat).add_child(turned);
    commands.entity(root).add_child(flat);
    (flat, turned, planes)
}

/// One plane, its nose along the x of whatever it is put on, or its shadow.
fn spawn_plane(
    commands: &mut Commands,
    look: &Look,
    owner: Option<PlayerId>,
    shadow: bool,
) -> Entity {
    let body = Sprite {
        image: look.base.clone(),
        custom_size: Some(Vec2::splat(PLANE)),
        color: if shadow {
            Color::srgba(0.0, 0.0, 0.0, 0.32)
        } else {
            Color::WHITE
        },
        ..default()
    };
    if shadow {
        return commands.spawn(body).id();
    }
    let tint = team_tint(owner);
    let team = team_layer_sprite(&body, look.team.clone(), tint);
    commands
        .spawn(body)
        .with_child((TeamLayer { tint }, team, Transform::from_xyz(0., 0., 1e-5)))
        .id()
}

/// Put the planes on the squadrons that have none yet, or whose owner has
/// better ones by now.
pub(crate) fn make_planes(
    mut commands: Commands,
    session: NonSend<SimSession>,
    server: Res<AssetServer>,
    new: Query<(Entity, &SimVisual), With<Unmade>>,
    made: Query<(Entity, &SimVisual, &Squadron), Without<Unmade>>,
) {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let mut make = |root: Entity, visual: &SimVisual, old: Option<&Squadron>| {
        let Some(entity) = find(snapshot, visual.sim_id) else {
            return;
        };
        let owner = entity.owner;
        let tier = info.tier_of(owner, shared::UnitType::Squadron);
        if let Some(old) = old {
            if old.tier == tier {
                return;
            }
            for flat in old.flat {
                commands.entity(flat).despawn();
            }
        }
        let look = look(&server, tier);
        let mut formation =
            |depth, shadow| spawn_formation(&mut commands, root, &look, owner, depth, shadow);
        let (flat, turned, planes) = formation(0.0, false);
        let (under, turning, shadows) = formation(SHADOWS - layers::AIRCRAFT, true);
        commands.entity(root).remove::<Unmade>().insert(Squadron {
            tier,
            owner,
            flat: [flat, under],
            turned: [turned, turning],
            planes: [planes, shadows],
            left: flying(health(entity)),
        });
    };
    for (root, visual) in &new {
        make(root, visual, None);
    }
    for (root, visual, squadron) in &made {
        make(root, visual, Some(squadron));
    }
}

/// A squadron in the air, as it was last drawn.
pub(crate) struct LastSeen {
    tick: u64,
    revealed: bool,
    from: Falling,
    left: usize,
}

/// Where a plane was when it was hit, and which way it was going.
#[derive(Clone, Copy)]
struct Falling {
    grid: Vec2,
    lift: f32,
    heading: Vec2,
    owner: Option<PlayerId>,
    tier: u8,
}

/// Turn and lift each formation, and let the planes it has lost fall.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn fly(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    server: Res<AssetServer>,
    mut squadrons: Query<(&SimVisual, &Transform, &mut Squadron)>,
    mut parts: Query<(&mut Transform, &mut Visibility), Without<SimVisual>>,
    mut clock: Local<f32>,
    mut seen: Local<HashMap<EntityId, LastSeen>>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        seen.clear();
        return;
    };
    if *state.get() == GameState::InGame {
        *clock += time.delta_secs();
    }
    let alpha = session.alpha.clamp(0.0, 1.0);
    let mut now = HashMap::with_capacity(seen.len());
    for (visual, place, mut squadron) in &mut squadrons {
        let Some(entity) = find(snapshot, visual.sim_id) else {
            continue;
        };
        // One at home is indoors, and hidden with its root. It takes off with
        // as many planes as are mended by then.
        let left = flying(health(entity));
        let Some(air) = entity.air.filter(|air| air.phase.airborne()) else {
            squadron.left = left;
            continue;
        };
        let grid = screen_to_grid(place.translation.truncate());
        let lift = height(snapshot, &air, grid);
        let toward = Vec2::from(air.heading);
        let heading = session
            .previous
            .as_ref()
            .and_then(|before| find(before, visual.sim_id)?.air)
            .map_or(toward, |before| {
                Vec2::from(before.heading).lerp(toward, alpha)
            })
            .try_normalize()
            .unwrap_or(toward);
        for (i, up) in [lift, 0.0].into_iter().enumerate() {
            if let Ok((mut at, _)) = parts.get_mut(squadron.flat[i]) {
                at.translation.y = up;
            }
            if let Ok((mut at, _)) = parts.get_mut(squadron.turned[i]) {
                at.rotation = Quat::from_rotation_z(drawn_angle(heading));
            }
        }
        for i in 0..PLANES {
            // Each drifts a little about its place, all in their own time.
            let beat = *clock * 1.9 + i as f32 * 2.1 + entity.id.0 as f32;
            let drift = Vec2::new((beat * 0.7).sin() * 0.05, beat.sin() * 0.06);
            for plane in [squadron.planes[0][i], squadron.planes[1][i]] {
                if let Ok((mut at, mut shown)) = parts.get_mut(plane) {
                    at.translation = (FORMATION[i] + drift).extend(at.translation.z);
                    shown.set_if_neq(if i < left {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    });
                }
            }
        }
        let from = Falling {
            grid,
            lift,
            heading,
            owner: squadron.owner,
            tier: squadron.tier,
        };
        if visual.revealed {
            for plane in left..squadron.left {
                fall(&mut commands, &server, from, plane);
            }
        }
        squadron.left = left;
        now.insert(
            entity.id,
            LastSeen {
                tick: snapshot.tick,
                revealed: visual.revealed,
                from,
                left,
            },
        );
    }
    // Shot down: those in the air a moment ago that are gone altogether.
    for (id, last) in seen.drain() {
        let since = snapshot.tick.checked_sub(last.tick);
        if last.revealed && since.is_some_and(|ticks| ticks <= JUMP) && find(snapshot, id).is_none()
        {
            for plane in 0..last.left {
                fall(&mut commands, &server, last.from, plane);
            }
        }
    }
    *seen = now;
}

/// A plane coming down.
#[derive(Component)]
pub(crate) struct Wreck {
    grid: Vec2,
    lift: f32,
    /// Tiles a second along the ground, and world px a second down.
    along: Vec2,
    down: f32,
    spin: f32,
    owner: Option<PlayerId>,
    /// Seconds to its next puff of smoke.
    smoke: f32,
    turned: Entity,
}

/// Start the `plane`th of a formation falling.
fn fall(commands: &mut Commands, server: &AssetServer, from: Falling, plane: usize) {
    let grid = from.grid + from.heading.rotate(FORMATION[plane]);
    let body = spawn_plane(commands, &look(server, from.tier), from.owner, false);
    let turned = commands
        .spawn((
            Transform::from_rotation(Quat::from_rotation_z(drawn_angle(from.heading))),
            Visibility::default(),
        ))
        .add_child(body)
        .id();
    // Each its own way.
    let side = [0.4, 1.0, -1.0][plane];
    commands
        .spawn((
            Wreck {
                grid,
                lift: from.lift,
                along: from.heading * 5.0 + from.heading.perp() * side,
                down: 6.0,
                spin: 4.5 * side,
                owner: from.owner,
                smoke: 0.0,
                turned,
            },
            Transform::from_translation(at_height(grid, from.lift)).with_scale(FLATTEN),
            Visibility::default(),
        ))
        .add_child(turned);
}

fn at_height(grid: Vec2, lift: f32) -> Vec3 {
    let ground = grid_to_screen(grid.x, grid.y);
    Vec3::new(ground.x, ground.y + lift, layers::AIRCRAFT)
}

/// Bring the wrecks down, smoking, to a burst where they land.
pub(crate) fn bring_down(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    server: Res<AssetServer>,
    mut wrecks: Query<(Entity, &mut Wreck, &mut Transform)>,
    mut turned: Query<&mut Transform, Without<Wreck>>,
    mut sounds: MessageWriter<WorldSound>,
) {
    if *state.get() != GameState::InGame {
        return;
    }
    let dt = time.delta_secs();
    for (entity, mut wreck, mut place) in &mut wrecks {
        wreck.down += 130.0 * dt;
        wreck.lift -= wreck.down * dt;
        let along = wreck.along * dt;
        wreck.grid += along;
        let ground = (wreck.owner, wreck.grid);
        if wreck.lift <= 0.0 {
            commands.entity(entity).despawn();
            crate::arrows::burst(&mut commands, &server, ground, 0.0);
            sounds.write(WorldSound {
                cue: Cue::Blast,
                position: grid_to_screen(wreck.grid.x, wreck.grid.y),
            });
            continue;
        }
        place.translation = at_height(wreck.grid, wreck.lift);
        if let Ok(mut turned) = turned.get_mut(wreck.turned) {
            turned.rotate_z(wreck.spin * dt);
        }
        wreck.smoke -= dt;
        if wreck.smoke <= 0.0 {
            wreck.smoke = 0.09;
            crate::arrows::burst(&mut commands, &server, ground, wreck.lift);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::sorties::tests::{airfield, squadron};
    use shared::AirPhase;

    #[test]
    fn a_plane_points_the_way_the_map_shows_it_flying() {
        for degrees in (0..360).step_by(30) {
            let heading = Vec2::from_angle((degrees as f32).to_radians());
            // The nose is along x in the picture. Turned, then flattened.
            let nose = Vec2::from_angle(drawn_angle(heading)) * FLATTEN.truncate();
            let ahead = grid_to_screen(heading.x, heading.y);
            assert!(nose.distance(ahead) < 1e-3, "{degrees}: {nose} {ahead}");
        }
    }

    #[test]
    fn it_climbs_from_its_base_wherever_that_is() {
        let mut world = WorldSnapshot::new(1);
        let mut flight = squadron(2, 1, AirPhase::Raiding);
        world.entities = vec![airfield(1, 40.), flight.clone()];
        let air = flight.air.unwrap();
        let up = |x: f32| height(&world, &air, Vec2::new(x, 0.));
        assert_eq!(up(40.), 0.0);
        assert!(up(43.) > 0.0 && up(43.) < up(45.));
        assert_eq!(up(60.), ALTITUDE);
        // With nowhere to land it stays up.
        flight.air.as_mut().unwrap().base = None;
        assert_eq!(height(&world, &flight.air.unwrap(), Vec2::ZERO), ALTITUDE);
    }

    #[test]
    fn it_flies_a_plane_fewer_for_each_third_of_its_health() {
        for (health, planes) in [
            (1.0, 3),
            (0.7, 3),
            (0.66, 2),
            (0.34, 2),
            (0.3, 1),
            (0.01, 1),
        ] {
            assert_eq!(flying(health), planes, "{health}");
        }
    }

    #[test]
    fn planes_fall_as_they_are_shot_down_and_not_as_a_squadron_takes_off() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .insert_resource(State::new(GameState::InGame))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ))
            .add_message::<WorldSound>()
            .insert_non_send(SimSession::default())
            .add_systems(Update, (make_planes, fly, bring_down).chain());
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..default()
        };
        let world = app.world_mut();
        world.non_send_mut::<SimSession>().info =
            Some(crate::session::MatchInfo::new(1, &setup, default()));
        let at = Vec2::new(30., 0.);
        let shot = |phase, hp| {
            let mut planes = squadron(2, 1, phase);
            planes.position = [at.x, 0., at.y];
            planes.health = Some((hp, 150));
            planes
        };
        let place = grid_to_screen(at.x, at.y).extend(0.);
        spawn_root(
            &mut world.commands(),
            &shot(AirPhase::Ready, 60),
            true,
            place,
        );
        world.flush();

        let mut tick = 0;
        let mut show = |app: &mut App, planes: Option<EntitySnapshot>| {
            tick += 1;
            let mut now = WorldSnapshot::new(tick);
            now.entities = [airfield(1, 0.)].into_iter().chain(planes).collect();
            app.world_mut().non_send_mut::<SimSession>().current = Some(now);
            app.update();
            let world = app.world_mut();
            world.query::<&Wreck>().iter(world).count()
        };
        // Off with two planes of its three: none has just been shot down.
        assert_eq!(show(&mut app, Some(shot(AirPhase::Ready, 60))), 0);
        assert_eq!(show(&mut app, Some(shot(AirPhase::Raiding, 60))), 0);
        // One is, and then the last.
        assert_eq!(show(&mut app, Some(shot(AirPhase::Raiding, 40))), 1);
        assert_eq!(show(&mut app, None), 2);
        // Down they come, with a bang each.
        let mut fallen = 2;
        for _ in 0..60 {
            fallen = show(&mut app, None);
        }
        assert_eq!(fallen, 0);
        let mut sounds = app.world_mut().resource_mut::<Messages<WorldSound>>();
        assert!(sounds.drain().count() <= 2, "one each at the most");
    }

    #[test]
    fn its_planes_are_over_everything_but_the_fog_and_their_shadows_under() {
        assert!(layers::AIRCRAFT > layers::SILHOUETTE && layers::AIRCRAFT < layers::FOG);
        assert!(SHADOWS > layers::GROUND_DECAL && SHADOWS < layers::OBJECTS);
    }
}
