//! Aircraft: a squadron is three planes in formation, drawn high over the
//! ground it is really over, with their shadows on that ground. It climbs
//! away from its base and comes down to it, leans into its turns, loses a
//! plane for each third of its hit points, and falls out of the sky, burning,
//! when it is shot down. For each squadron that is at home a plane stands on
//! the airfield's apron.
//!
//! The planes' sheets hold poses, not steps in time (`tools/art/blender/
//! aircraft.py`): eight rows, and along each the turn from its heading to the
//! next one's. [`pose`] finds the nearest. What is missing to the real
//! heading, up to 6 degrees, is made up by turning the picture on the
//! ground's plane, so a turn is smooth.
//!
//! Presentation only.

mod runway;

use runway::{Runway, Station};
use std::collections::HashMap;
use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_4, TAU};

use bevy::camera::visibility::RenderLayers;
use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use shared::{
    AirPhase, AirState, BuildingType, Culture, EntityId, EntitySnapshot, EntityType, PlayerId,
    UnitType, WorldSnapshot,
};

use crate::arrows::{burn, play_clip, Clip};
use crate::fog::FogOfWar;
use crate::game_state::{GameState, PlayerCultures};
use crate::input::SelectionState;
use crate::iso::{grid_to_screen, screen_to_grid, TILE_H, TILE_W};
use crate::overlays::{team_tint, TeamLayer};
use crate::presentation::{depth, effect_step, snapshots_advanced, SimVisual};
use crate::render::{atlas_index, layers, ArtAssets, CitizenAnim, CitizenArt, SheetAnim};
use crate::session::SimSession;
use crate::sound::{Cue, WorldSound};

/// How high a squadron flies, in world px above the ground it is over.
pub(crate) const ALTITUDE: f32 = 84.0;
/// Planes in a squadron.
const PLANES: usize = 3;
/// Each one's place in the formation, in tiles ahead and to the left of its
/// middle: the leader, and one behind each wing.
pub(crate) const FORMATION: [Vec2; PLANES] = [
    Vec2::new(0.8, 0.0),
    Vec2::new(-0.55, 1.4),
    Vec2::new(-0.55, -1.4),
];
/// The ground a shadow's picture shows, in tiles a side (`PLANFORM` in
/// aircraft.py), and how dark it is.
const SHADOW_TILES: f32 = 1.8;
const SHADE: f32 = 0.34;
/// What lies flat on the grid's plane, turned an eighth and then scaled by
/// this, is as `grid_to_screen` projects it.
const FLATTEN: Vec3 = Vec3::new(TILE_W * FRAC_1_SQRT_2, TILE_H * FRAC_1_SQRT_2, 1.0);
/// The shadows, under everything that stands on the ground.
const SHADOWS: f32 = layers::GROUND_DECAL + 0.1;
/// Its owner's colours are drawn this far over a plane, and the next plane in
/// front of it this far.
const COLOURS: f32 = 1.0e-5;
const IN_FRONT: f32 = 2.0e-5;
/// Headings in a sheet of planes in the air, from one row to the next
/// (`STEPS` in aircraft.py). A turn's has as many for each of its banks.
pub(crate) const STEPS: usize = 4;
/// The banks a turn is drawn at, in degrees (`BANKS` in aircraft.py).
pub(crate) const BANKS: [f32; 2] = [16.0, 32.0];
/// The turn that takes the steepest of them, in radians a second: about what
/// a Biplane needs to circle.
const HARD_TURN: f32 = 2.0;
/// Snapshots further apart than this, in ticks, are a jump in time (a
/// replay's), not a fight in which something was shot down.
const JUMP: u64 = 100;

/// The angle to draw something at that flies along `heading` on the grid.
fn drawn_angle(heading: Vec2) -> f32 {
    heading.to_angle() + FRAC_PI_4
}

/// 0 up to `from`, 1 past `to`, and smoothly between.
fn ease([from, to]: [f32; 2], x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Where to aim flak, including the launch the client is currently
/// drawing. A snapshot by itself cannot distinguish a newly launched
/// squadron from a patrol flying over the runway.
pub(crate) fn height(
    snapshot: &WorldSnapshot,
    air: &AirState,
    grid: Vec2,
    squadron: Option<&Squadron>,
) -> f32 {
    if let Some(stations) = squadron.and_then(|s| s.stations) {
        return stations[0].lift;
    }
    match air.phase {
        AirPhase::Returning => {
            ALTITUDE * runway::approach(snapshot, air, grid).map_or(1., runway::altitude)
        }
        AirPhase::Ready | AirPhase::Rearming => 0.,
        _ => ALTITUDE,
    }
}

/// Preserve the full salvo and its distinct impact points. The remaining
/// planes share the releases, starting at the actual interpolated sprite
/// positions rather than empty places in the original formation.
pub(crate) fn bomb_offset(
    shooter: &EntitySnapshot,
    air: &AirState,
    bomb: usize,
    squadron: Option<&Squadron>,
) -> Vec2 {
    let left = flying(health(shooter));
    if let Some(stations) = squadron.and_then(|s| s.stations) {
        let drawn = stations[..left]
            .iter()
            .take_while(|p| p.opacity > 0.)
            .count()
            .max(1);
        let at = stations[bomb % drawn];
        // loose_arrows adds the leader's height to every projectile.
        let lift = screen_to_grid(Vec2::Y * (at.lift - stations[0].lift));
        at.grid - place_of(shooter) + lift
    } else {
        Vec2::from(air.heading).rotate(FORMATION[bomb % left])
    }
}

/// How many of its planes a squadron still has at this share of its health.
fn flying(health: f32) -> usize {
    ((health * PLANES as f32).ceil() as usize).clamp(1, PLANES)
}

fn find(snapshot: &WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    let index = snapshot.entities.binary_search_by_key(&id, |e| e.id).ok()?;
    Some(&snapshot.entities[index])
}

fn place_of(entity: &EntitySnapshot) -> Vec2 {
    Vec2::new(entity.position[0], entity.position[2])
}

fn health(entity: &EntitySnapshot) -> f32 {
    let (left, most) = entity.health.unwrap_or((1, 1));
    left as f32 / most.max(1) as f32
}

/// The row and the step in a sheet of eight rows of `steps` headings each
/// that is nearest to `angle`, and the angle that is left to it.
fn pose(angle: f32, steps: usize) -> (usize, usize, f32) {
    let all = 8 * steps;
    let step = TAU / all as f32;
    let nearest = (angle / step).round();
    let index = (nearest as i64).rem_euclid(all as i64) as usize;
    (index / steps, index % steps, angle - nearest * step)
}

/// Which of the [`BANKS`] a plane is drawn at that leans this far, in
/// degrees, or `None` if it is as good as level. It holds the one it has,
/// `now`, until it is well past halfway to the next.
fn lean(bank: f32, now: Option<usize>) -> Option<usize> {
    const SLACK: f32 = 2.5;
    let bank = bank.abs();
    let nearest = |bank: f32| {
        let middle = (BANKS[0] + BANKS[1]) / 2.0;
        (bank > BANKS[0] / 2.0).then_some(usize::from(bank > middle))
    };
    if [bank - SLACK, bank + SLACK].map(nearest).contains(&now) {
        now
    } else {
        nearest(bank)
    }
}

/// Which planes a squadron has: its owner's culture and its tier's era.
type Look = (Culture, u8);

fn art_of(art: Option<&ArtAssets>, look: Look) -> Option<&CitizenArt> {
    art?.unit(UnitType::Squadron, look.0, look.1)
}

/// The sheet of one of its clips, once it is here.
fn sheet(art: Option<&ArtAssets>, look: Look, anim: CitizenAnim) -> Option<&SheetAnim> {
    let art = art_of(art, look)?;
    art.has(anim).then(|| art.anim(anim)).filter(|s| s.here)
}

/// A cell of a sheet: its row, and which one along it.
type Cell<'a> = (&'a SheetAnim, usize, usize);

/// The cell of `anim`'s sheet nearest to `angle`, for the clips that are all
/// headings.
fn cell(
    art: Option<&ArtAssets>,
    look: Look,
    anim: CitizenAnim,
    angle: f32,
) -> Option<(Cell<'_>, f32)> {
    let sheet = sheet(art, look, anim)?;
    let (row, step, rest) = pose(angle, sheet.frames);
    Some(((sheet, row, step), rest))
}

/// The sprites of planes and of their owners' colours. Their own code moves
/// them.
type Sprites<'w, 's> = Query<
    'w,
    's,
    (
        &'static mut Sprite,
        &'static mut Anchor,
        &'static mut Visibility,
    ),
    Without<SimVisual>,
>;

/// A plane drawn from a sheet, whether it flies, falls, stands or lies there:
/// its sprite, and its owner's colours over it.
#[derive(Clone, Copy)]
struct Plane {
    body: Entity,
    team: Entity,
}

impl Plane {
    /// One with nothing to see until [`Self::show`] says from what.
    fn spawn(commands: &mut Commands, tint: Color, at: Transform) -> Self {
        let team = commands
            .spawn((
                TeamLayer { tint },
                Sprite::from_color(tint, Vec2::ONE),
                Transform::from_xyz(0.0, 0.0, COLOURS),
            ))
            .id();
        let body = commands
            .spawn((Sprite::default(), at, Visibility::Hidden))
            .add_child(team)
            .id();
        Self { body, team }
    }

    /// Draw it from this cell, this solid, or not at all.
    fn show(self, sprites: &mut Sprites, cell: Option<Cell>, alpha: f32) {
        if let Ok((.., mut shown)) = sprites.get_mut(self.body) {
            shown.set_if_neq(match cell {
                Some(_) => Visibility::Inherited,
                None => Visibility::Hidden,
            });
        }
        let Some((sheet, row, column)) = cell else {
            return;
        };
        let index = atlas_index(row, column, sheet.frames, sheet.directions);
        let layers = [
            (self.body, Some(&sheet.layers.base)),
            (self.team, sheet.layers.team.as_ref()),
        ];
        for (entity, image) in layers {
            let (Some(image), Ok((mut sprite, mut anchor, _))) = (image, sprites.get_mut(entity))
            else {
                continue;
            };
            anchor.set_if_neq(sheet.anchor);
            // Only a sprite that changes is looked at again to be drawn.
            let atlas = sprite.texture_atlas.as_ref();
            let same = sprite.image == *image
                && sprite.color.alpha() == alpha
                && atlas.is_some_and(|atlas| atlas.index == index && atlas.layout == sheet.layout);
            if !same {
                sprite.image = image.clone();
                sprite.custom_size = Some(sheet.size);
                sprite.color.set_alpha(alpha);
                sprite.texture_atlas = Some(TextureAtlas {
                    layout: sheet.layout.clone(),
                    index,
                });
            }
        }
    }
}

/// The shape of the shadow of a plane of this look, nose along x.
fn shadow(server: &AssetServer, art: Option<&ArtAssets>, look: Look) -> Sprite {
    let era = art.and_then(|art| art.era_key(look.1));
    let era = era.unwrap_or("industrial");
    Sprite {
        image: server.load(format!("sprites/aircraft/squadron_{era}_shadow.png")),
        custom_size: Some(Vec2::splat(SHADOW_TILES)),
        color: Color::WHITE.with_alpha(SHADE),
        ..default()
    }
}

/// A squadron's root, before its planes are on it.
#[derive(Component)]
pub(crate) struct Unmade;

/// The planes and shadows under a squadron's root.
#[derive(Component)]
pub(crate) struct Squadron {
    pub(crate) look: Look,
    owner: Option<PlayerId>,
    /// What lies flat on the ground's plane: where the planes are, lifted off
    /// it, and their shadows on it.
    flat: [Entity; 2],
    /// Under each of those, what turns the way they fly.
    turned: [Entity; 2],
    planes: [Plane; PLANES],
    shadows: [Entity; PLANES],
    /// How many were flying when last looked at.
    left: usize,
    runway: Runway,
    stations: Option<[Station; PLANES]>,
    /// Each plane eases into the turn at its own rate, leader first.
    bank: [f32; PLANES],
    drawn: [Option<usize>; PLANES],
}

impl Squadron {
    /// The clip its planes are drawn from.
    pub(crate) fn anim(&self) -> CitizenAnim {
        self.clip(0)
    }

    fn clip(&self, plane: usize) -> CitizenAnim {
        match self.drawn[plane] {
            None => CitizenAnim::Fly,
            Some(_) if self.bank[plane] > 0.0 => CitizenAnim::Left,
            Some(_) => CitizenAnim::Right,
        }
    }

    /// The cell its planes are drawn from that fly this way: level, while the
    /// sheet for the turn is on its way.
    fn cell<'a>(
        &self,
        art: Option<&'a ArtAssets>,
        plane: usize,
        (row, step): (usize, usize),
    ) -> Option<Cell<'a>> {
        let turning = sheet(art, self.look, self.clip(plane));
        match (self.drawn[plane], turning) {
            (Some(bank), Some(sheet)) => Some((sheet, row, bank * STEPS + step)),
            _ => Some((sheet(art, self.look, CitizenAnim::Fly)?, row, step)),
        }
    }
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
            // Its sprite is only there because every root has one: on no
            // layer, it isn't drawn. What hangs on it is.
            RenderLayers::none(),
            Unmade,
        ))
        .id();
    (root, ALTITUDE + 30.0)
}

/// What lies on the ground's plane under `root` at this depth, turning
/// together, with `held` on it.
fn spawn_flat(
    commands: &mut Commands,
    root: Entity,
    depth: f32,
    held: &[Entity; PLANES],
) -> (Entity, Entity) {
    let turned = commands
        .spawn((Transform::default(), Visibility::default()))
        .add_children(held)
        .id();
    let at = Transform::from_xyz(0.0, 0.0, depth).with_scale(FLATTEN);
    let flat = commands
        .spawn((at, Visibility::default(), ChildOf(root)))
        .add_child(turned)
        .id();
    (flat, turned)
}

/// Put the planes on the squadrons that have none yet, or whose owner has
/// better ones by now.
pub(crate) fn make_planes(
    mut commands: Commands,
    session: NonSend<SimSession>,
    server: Res<AssetServer>,
    art: Option<Res<ArtAssets>>,
    cultures: Res<PlayerCultures>,
    new: Query<(Entity, &SimVisual), With<Unmade>>,
    made: Query<(Entity, &SimVisual, &Squadron), Without<Unmade>>,
) {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let art = art.as_deref();
    let mut make = |root: Entity, visual: &SimVisual, old: Option<&Squadron>| {
        let Some(entity) = find(snapshot, visual.sim_id) else {
            return;
        };
        let owner = entity.owner;
        let look = (cultures.of(owner), info.look_era(owner, UnitType::Squadron));
        if let Some(old) = old {
            // Not before there is something of the new ones to draw.
            if old.look == look || !art_of(art, look).is_none_or(CitizenArt::any_here) {
                return;
            }
            for flat in old.flat {
                commands.entity(flat).despawn();
            }
        }
        let tint = team_tint(owner);
        let planes = [(); PLANES].map(|()| Plane::spawn(&mut commands, tint, default()));
        let shape = shadow(&server, art, look);
        let shadows = [(); PLANES].map(|()| commands.spawn(shape.clone()).id());
        let bodies = planes.map(|plane| plane.body);
        let (flat, turned) = spawn_flat(&mut commands, root, 0.0, &bodies);
        let below = SHADOWS - layers::AIRCRAFT;
        let (under, turning) = spawn_flat(&mut commands, root, below, &shadows);
        commands.entity(root).remove::<Unmade>().insert(Squadron {
            look,
            owner,
            flat: [flat, under],
            turned: [turned, turning],
            planes,
            shadows,
            left: flying(health(entity)),
            runway: default(),
            stations: None,
            bank: default(),
            drawn: default(),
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
    from: Hit,
    left: usize,
}

/// Where a squadron was when it was hit, and which way it was going.
#[derive(Clone, Copy)]
struct Hit {
    stations: [Station; PLANES],
    owner: Option<PlayerId>,
    look: Look,
}

/// A plane in view: how far back on the map it is, its sprite, and the depth
/// of its squadron's root.
type InView = (f32, Entity, f32);

/// Turn and lift each formation, and let the planes it has lost fall.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn fly(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    server: Res<AssetServer>,
    art: Option<Res<ArtAssets>>,
    mut squadrons: Query<(&SimVisual, &Transform, &mut Squadron)>,
    mut parts: Query<&mut Transform, Without<SimVisual>>,
    mut sprites: Sprites,
    mut sounds: MessageWriter<WorldSound>,
    mut clock: Local<f32>,
    (mut seen, mut in_view): (Local<HashMap<EntityId, LastSeen>>, Local<Vec<InView>>),
) {
    let Some(snapshot) = session.current.as_ref() else {
        seen.clear();
        return;
    };
    let art = art.as_deref();
    if session.watching() && !snapshots_advanced(&session) {
        // Even a short jump can skip a whole squadron's last flight.
        seen.clear();
    }
    let dt = effect_step(state.get(), &session, time.delta_secs());
    *clock += dt;
    let alpha = session.alpha.clamp(0.0, 1.0);
    let mut now = HashMap::with_capacity(seen.len());
    for (visual, place, mut squadron) in &mut squadrons {
        let Some(entity) = find(snapshot, visual.sim_id) else {
            continue;
        };
        // One at home is on the apron ([`park`]), and its root hidden. It
        // takes off with as many planes as are mended by then.
        let left = flying(health(entity));
        let Some(air) = entity.air.filter(|air| air.phase.airborne()) else {
            squadron.left = left;
            squadron.runway = default();
            squadron.stations = None;
            squadron.bank = default();
            squadron.drawn = default();
            continue;
        };
        let grid = screen_to_grid(place.translation.truncate());
        // Do not carry an old turn, launch or loss across a seek.
        let followed = seen
            .get(&entity.id)
            .and_then(|last| snapshot.tick.checked_sub(last.tick))
            .is_some_and(|ticks| ticks <= JUMP);
        if !followed {
            squadron.runway = default();
            squadron.bank = default();
            squadron.drawn = default();
        }
        let toward = Vec2::from(air.heading);
        let before = session.previous.as_ref().and_then(|was| {
            let ticks = snapshot.tick.checked_sub(was.tick)?;
            (ticks <= JUMP).then_some((was.tick, ticks, find(was, visual.sim_id)?.air?))
        });
        let launch = before
            .filter(|(_, _, was)| !was.phase.airborne() && was.base == air.base)
            .map(|(tick, ..)| tick);
        let lag = before.map_or(0., |(_, ticks, _)| ticks as f32 * (1. - alpha));
        let route = squadron.runway.route(
            snapshot,
            entity.id,
            &air,
            grid,
            launch,
            lag,
            session.tick_rate,
        );
        let previous = before.filter(|(_, _, was)| was.phase.airborne());
        let heading = previous
            .map_or(toward, |(_, _, was)| {
                Vec2::from(was.heading).lerp(toward, alpha)
            })
            .try_normalize()
            .unwrap_or(toward);
        let turn = previous.map_or(0.0, |(_, ticks, was)| {
            Vec2::from(was.heading).angle_to(toward) * session.tick_rate as f32
                / ticks.max(1) as f32
        });
        let wanted = (turn / HARD_TURN).clamp(-1.0, 1.0) * BANKS[1];
        let turned = Quat::from_rotation_z(drawn_angle(heading));
        for pivot in squadron.turned {
            if let Ok(mut at) = parts.get_mut(pivot) {
                at.rotation = turned;
            }
        }
        // Idle art is anchored on its wheels and flying art on its
        // fuselage. Account for the change of pivot at lift-off.
        let wheels = runway::wheel_height(squadron.look.1);
        let stations: [Station; PLANES] = std::array::from_fn(|i| {
            let beat = *clock * 1.9 + i as f32 * 2.1 + entity.id.0 as f32;
            let drift = Vec2::new((beat * 0.7).sin() * 0.05, beat.sin() * 0.06);
            let response = [4.5, 3.5, 2.9][i];
            let bank = squadron.bank[i];
            squadron.bank[i] += (wanted - bank) * (1.0 - (-response * dt).exp());
            Station::new(route, grid, heading, squadron.bank[i], i, drift, wheels)
        });
        let lift = stations[0].lift;
        if let Ok(mut at) = parts.get_mut(squadron.flat[0]) {
            at.translation.y = lift;
        }
        for (i, station) in stations.iter().copied().enumerate() {
            let Station {
                grid: over,
                lift: height,
                nose,
                opacity,
            } = station;
            let bank = squadron.bank[i] * ((height - wheels) / (ALTITUDE - wheels));
            squadron.drawn[i] = lean(bank, squadron.drawn[i]);
            let (row, step, rest) = pose(nose.to_angle(), STEPS);
            let flight = squadron.cell(art, i, (row, step));
            let parked = if height <= wheels || flight.is_none() {
                cell(art, squadron.look, CitizenAnim::Idle, nose.to_angle())
            } else {
                None
            };
            let (picture, rest, raised) = match parked {
                Some((idle, _)) => (Some(idle), 0., height - wheels),
                None => (flight, rest, height),
            };
            // Undo the formation's turn. The sprite sits directly above its
            // shadow, at its own height as the wingmen follow the leader.
            let local = Vec2::new(heading.x, -heading.y);
            let at = local.rotate(over - grid);
            let air = at + local.rotate(screen_to_grid(Vec2::Y * (raised - lift)));
            let Plane { body, .. } = squadron.planes[i];
            if let Ok(mut place) = parts.get_mut(body) {
                let z = place.translation.z;
                *place = Transform {
                    translation: air.extend(z),
                    rotation: turned.inverse() * Quat::from_rotation_z(rest),
                    scale: 1.0 / FLATTEN,
                };
            }
            if let Ok(mut place) = parts.get_mut(squadron.shadows[i]) {
                place.translation = at.extend(0.0);
                place.rotation = Quat::from_rotation_z(heading.angle_to(nose));
                place.scale.y = bank.to_radians().cos();
            }
            let shown = i < left && opacity > 0.;
            squadron.planes[i].show(&mut sprites, picture.filter(|_| shown), opacity);
            if let Ok((mut shade, _, mut visibility)) = sprites.get_mut(squadron.shadows[i]) {
                if shade.color.alpha() != SHADE * opacity {
                    shade.color.set_alpha(SHADE * opacity);
                }
                visibility.set_if_neq(if shown && parked.is_none() {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                });
            }
            if shown && visual.revealed {
                in_view.push((over.x + over.y, body, place.translation.z));
            }
        }
        squadron.stations = Some(stations);
        let from = Hit {
            stations,
            owner: squadron.owner,
            look: squadron.look,
        };
        if visual.revealed && followed {
            for plane in left..squadron.left {
                fall(&mut commands, &server, art, from, plane, true);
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
    // The nearer in front, each with its own colours on it.
    in_view.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    for (rank, (_, body, root)) in in_view.drain(..).enumerate() {
        if let Ok(mut place) = parts.get_mut(body) {
            place.translation.z = layers::AIRCRAFT - root + rank as f32 * IN_FRONT;
        }
    }
    // Shot down: those in the air a moment ago that are gone altogether.
    for (id, last) in seen.drain() {
        let since = snapshot.tick.checked_sub(last.tick);
        if last.revealed && since.is_some_and(|ticks| ticks <= JUMP) && find(snapshot, id).is_none()
        {
            // Its engine cuts out, and it is heard to hit the ground.
            let from = last.from;
            let leader = from.stations[0];
            sounds.write(WorldSound {
                cue: Cue::ShotDown,
                position: grid_to_screen(leader.grid.x, leader.grid.y) + Vec2::Y * leader.lift,
            });
            for plane in 0..last.left {
                fall(&mut commands, &server, art, from, plane, false);
            }
        }
    }
    *seen = now;
}

/// Where an airfield's squadrons stand while they are at home, in tiles from
/// its middle, and which way their noses point, in degrees (`STANDS` in
/// `tools/art/blender/industrial_air.py`).
const STANDS: [(Vec2, f32); 3] = [
    (Vec2::new(-1.5, -0.5), 246.0),
    (Vec2::new(0.12, -0.24), 246.0),
    (Vec2::new(1.62, -0.5), 246.0),
];

/// The apron of an airfield, with a plane on each stand while its squadron is
/// at home.
#[derive(Component)]
pub(crate) struct Apron {
    planes: [Plane; STANDS.len()],
    /// What stands on each.
    pub(crate) looks: [Option<Look>; STANDS.len()],
}

impl Apron {
    /// The planes for the stands of the airfield at `root`.
    pub(crate) fn lay(commands: &mut Commands, root: Entity, owner: Option<PlayerId>) {
        let planes = STANDS.map(|(at, _)| {
            // Over the airfield and the light on it, the nearer in front.
            let z = 5.0e-5 - (at.x + at.y) * 1.0e-5;
            let place = grid_to_screen(at.x, at.y).extend(z);
            Plane::spawn(
                commands,
                team_tint(owner),
                Transform::from_translation(place),
            )
        });
        commands
            .entity(root)
            .add_children(&planes.map(|plane| plane.body))
            .insert(Self {
                planes,
                looks: default(),
            });
    }
}

/// Who lives at each base, in the order they were trained: whose each is, and
/// whether it is out. And the match and the tick that was looked up for.
#[derive(Default)]
pub(crate) struct Homes {
    of: Option<(u64, u64)>,
    living: HashMap<EntityId, Vec<(Option<PlayerId>, bool)>>,
}

impl Homes {
    /// Look again if time has gone on. It takes a look at everything there
    /// is, so not on every frame.
    fn look(&mut self, seed: u64, snapshot: &WorldSnapshot) {
        let now = Some((seed, snapshot.tick));
        if std::mem::replace(&mut self.of, now) == now {
            return;
        }
        self.living.clear();
        for squadron in &snapshot.entities {
            if let Some(base) = squadron.air.and_then(|air| air.base) {
                let lives = self.living.entry(base).or_default();
                lives.push((squadron.owner, squadron.airborne()));
            }
        }
    }
}

/// Stand the squadrons that are at home on their airfields' aprons. Each has
/// a stand of its own, so an empty one says which are out.
pub(crate) fn park(
    session: NonSend<SimSession>,
    art: Option<Res<ArtAssets>>,
    cultures: Res<PlayerCultures>,
    mut aprons: Query<(&SimVisual, &mut Apron)>,
    mut sprites: Sprites,
    mut homes: Local<Homes>,
) {
    if aprons.is_empty() {
        return;
    }
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let art = art.as_deref();
    homes.look(session.seed, snapshot);
    for (visual, mut apron) in &mut aprons {
        let lives = homes.living.get(&visual.sim_id);
        let lives = lives.map_or(&[][..], |lives| lives);
        for (i, (_, degrees)) in STANDS.into_iter().enumerate() {
            let home = lives.get(i).filter(|_| visual.revealed);
            let look = home
                .filter(|(_, out)| !out)
                .map(|&(owner, _)| (cultures.of(owner), info.look_era(owner, UnitType::Squadron)));
            let stand = |look| cell(art, look, CitizenAnim::Idle, f32::to_radians(degrees));
            let new = look.and_then(stand);
            // Its old look, until there is something of the new one.
            if apron.looks[i] != look
                && (new.is_some() || look.is_none() || apron.looks[i].is_none())
            {
                apron.looks[i] = look;
            }
            let shown = new.or_else(|| apron.looks[i].and_then(stand));
            apron.planes[i].show(&mut sprites, shown.map(|(cell, _)| cell), 1.0);
        }
    }
}

/// A plane coming down. Its shadow is held by its sprite.
#[derive(Component)]
pub(crate) struct Shot {
    grid: Vec2,
    lift: f32,
    /// Tiles a second along the ground, and world px a second down.
    along: Vec2,
    down: f32,
    /// Where its nose points, and how fast it spins, in radians.
    angle: f32,
    spin: f32,
    owner: Option<PlayerId>,
    look: Look,
    /// World px to its next puff of fire and smoke.
    fire: f32,
    /// Whether it is still to be heard as it lands.
    unheard: bool,
    plane: Plane,
    /// What lies flat on the ground under it, and the shadow turning there.
    shadow: [Entity; 2],
}

/// What is left of one that came down on open land.
#[derive(Component)]
pub(crate) struct Wreck {
    grid: Vec2,
    angle: f32,
    owner: Option<PlayerId>,
    look: Look,
    age: f32,
    /// Seconds to its next one.
    fire: f32,
    plane: Plane,
}

/// Seconds a wreck burns, how long it lies there in all, and how long it
/// takes to fade at the end of that.
const BURNS: f32 = 9.0;
const LIES: f32 = 22.0;
const FADES: f32 = 3.0;
/// The most of them at a time. The oldest go first.
const WRECKS: usize = 24;
/// World px between the puffs of a plane that falls.
const PUFF: f32 = 8.0;

/// Start the `plane`th of a formation falling.
fn fall(
    commands: &mut Commands,
    server: &AssetServer,
    art: Option<&ArtAssets>,
    from: Hit,
    plane: usize,
    unheard: bool,
) {
    let station = from.stations[plane];
    if station.opacity <= 0. {
        return;
    }
    // Each its own way.
    let side = [0.5, 1.0, -1.0][plane];
    let body = Plane::spawn(commands, team_tint(from.owner), default());
    let turned = commands.spawn(shadow(server, art, from.look)).id();
    let flat = commands
        .spawn((
            Transform::default(),
            Visibility::default(),
            ChildOf(body.body),
        ))
        .add_child(turned)
        .id();
    commands.entity(body.body).insert(Shot {
        grid: station.grid,
        lift: station.lift,
        along: station.nose * 4.5 + station.nose.perp() * side,
        down: 4.0,
        angle: station.nose.to_angle(),
        spin: 4.2 * side,
        owner: from.owner,
        look: from.look,
        fire: 0.0,
        unheard,
        plane: body,
        shadow: [flat, turned],
    });
}

/// Whether a building stands at `grid`, so that a wreck would lie in it.
fn built_on(session: &SimSession, grid: Vec2) -> bool {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return false;
    };
    snapshot.entities.iter().any(|entity| {
        let EntityType::Building(kind) = entity.entity_type else {
            return false;
        };
        let wide = info.building_def(kind).map_or(1, |def| def.footprint) as f32;
        let off = (grid - place_of(entity)).abs().max_element();
        kind != BuildingType::Farm && off < wide / 2.0 + 0.7
    })
}

/// Bring those that are shot down to the ground, burning, and leave the wreck
/// there for a while, or send up a column of water.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(crate) fn bring_down(
    mut commands: Commands,
    (time, state): (Res<Time>, Res<State<GameState>>),
    session: NonSend<SimSession>,
    server: Res<AssetServer>,
    art: Option<Res<ArtAssets>>,
    fog: Option<Res<FogOfWar>>,
    selection: Res<SelectionState>,
    mut shot: Query<(Entity, &mut Shot)>,
    mut wrecks: Query<(Entity, &mut Wreck)>,
    mut puffs: Local<u32>,
    mut parts: Query<&mut Transform, Without<SimVisual>>,
    mut sprites: Sprites,
    mut sounds: MessageWriter<WorldSound>,
) {
    let art = art.as_deref();
    let hidden = |owner: Option<PlayerId>, at: Vec2| {
        fog.as_ref()
            .is_some_and(|fog| !fog.shows(selection.active_player, owner, at.x, at.y))
    };
    if session.watching() && !snapshots_advanced(&session) {
        for (entity, _) in &shot {
            commands.entity(entity).despawn();
        }
        for (entity, _) in &wrecks {
            commands.entity(entity).despawn();
        }
        return;
    }
    let dt = effect_step(state.get(), &session, time.delta_secs());
    for (rank, (entity, mut shot)) in shot.iter_mut().enumerate() {
        // Down in the 2.3 seconds that `shot_down` takes to its crash
        // (`tools/audio/aircraft.py`).
        shot.down += 29.0 * dt;
        let was = grid_to_screen(shot.grid.x, shot.grid.y) + Vec2::Y * shot.lift;
        shot.lift -= shot.down * dt;
        shot.angle += shot.spin * dt;
        let along = shot.along * dt;
        shot.grid += along;
        let ground = (shot.owner, shot.grid);
        let at = grid_to_screen(shot.grid.x, shot.grid.y);
        if shot.lift <= 0.0 {
            commands.entity(entity).despawn();
            if hidden(shot.owner, shot.grid) {
                continue;
            }
            let map = session.info.as_ref().map(|info| info.map());
            let land = map.is_none_or(|map| map.is_land(shot.grid.x, shot.grid.y));
            let (clip, cue) = if land {
                (Clip::Blast, Cue::Blast)
            } else {
                (Clip::Splash, Cue::Splash)
            };
            play_clip(&mut commands, &server, ground, clip, 92.0);
            if shot.unheard {
                sounds.write(WorldSound { cue, position: at });
            }
            if land && !built_on(&session, shot.grid) {
                let place = Transform::from_translation(at.extend(depth(shot.grid)));
                // Sooty.
                let tint = team_tint(shot.owner).mix(&Color::BLACK, 0.45);
                let plane = Plane::spawn(&mut commands, tint, place);
                commands.entity(plane.body).insert(Wreck {
                    grid: shot.grid,
                    angle: shot.angle,
                    owner: shot.owner,
                    look: shot.look,
                    age: 0.0,
                    fire: 0.0,
                    plane,
                });
            }
            continue;
        }
        let falls = cell(art, shot.look, CitizenAnim::Spin, shot.angle);
        // Its picture turned by what the sheet lacks, as its nose would be.
        let nose = |angle: f32| {
            let way = Vec2::from_angle(angle);
            grid_to_screen(way.x, way.y)
        };
        let rest = falls.map_or(0.0, |(_, rest)| rest);
        let lacks = Quat::from_rotation_z(nose(shot.angle - rest).angle_to(nose(shot.angle)));
        shot.plane
            .show(&mut sprites, falls.map(|(cell, _)| cell), 1.0);
        // Behind those still flying.
        let z = layers::AIRCRAFT - 0.02 + rank as f32 * IN_FRONT;
        if let Ok(mut place) = parts.get_mut(entity) {
            place.translation = (at + Vec2::Y * shot.lift).extend(z);
            place.rotation = lacks;
        }
        let [flat, turned] = shot.shadow;
        if let Ok(mut place) = parts.get_mut(flat) {
            let down = Vec3::new(0.0, -shot.lift, SHADOWS - z);
            *place = Transform {
                translation: lacks.inverse() * down,
                rotation: lacks.inverse(),
                scale: FLATTEN,
            };
        }
        if let Ok(mut place) = parts.get_mut(turned) {
            place.rotation = Quat::from_rotation_z(shot.angle + FRAC_PI_4);
        }
        // All along its way, however few frames that takes.
        let way = at + Vec2::Y * shot.lift - was;
        while shot.fire < way.length() {
            let place = was + way.normalize() * shot.fire;
            burn(&mut commands, &server, ground, place, 68.0, *puffs);
            *puffs = puffs.wrapping_add(1);
            shot.fire += PUFF;
        }
        shot.fire -= way.length();
    }
    let mut ages: Vec<f32> = wrecks.iter().map(|(_, wreck)| wreck.age).collect();
    ages.sort_unstable_by(f32::total_cmp);
    let oldest = ages.get(WRECKS).copied().unwrap_or(LIES);
    for (entity, mut wreck) in &mut wrecks {
        if wreck.age >= oldest || hidden(wreck.owner, wreck.grid) {
            commands.entity(entity).despawn();
            continue;
        }
        wreck.age += dt;
        let lies = cell(art, wreck.look, CitizenAnim::Wreck, wreck.angle);
        let alpha = ((LIES - wreck.age) / FADES).clamp(0.0, 1.0);
        wreck
            .plane
            .show(&mut sprites, lies.map(|(cell, _)| cell), alpha);
        wreck.fire -= dt;
        if wreck.fire <= 0.0 && dt > 0.0 && wreck.age < BURNS {
            // Less and less as it burns out.
            let spent = wreck.age / BURNS;
            wreck.fire = 0.1 + 0.18 * spent;
            let ground = (wreck.owner, wreck.grid);
            let at = grid_to_screen(wreck.grid.x, wreck.grid.y) + Vec2::Y * 13.0;
            let size = 66.0 - 23.0 * spent;
            burn(&mut commands, &server, ground, at, size, *puffs);
            *puffs = puffs.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrows::Effect;
    use crate::input::sorties::tests::{airfield, squadron};
    use crate::render::{load_art_assets, Need};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn final_approach_descends_to_its_own_base() {
        let mut world = WorldSnapshot::new(1);
        let mut flight = squadron(2, 1, AirPhase::Returning);
        world.entities = vec![airfield(1, 40.), flight.clone()];
        let air = flight.air.unwrap();
        let up = |x: f32| height(&world, &air, Vec2::new(x, 0.), None);
        assert_eq!(up(40.), 0.0);
        assert!(up(43.) > 0.0 && up(43.) < up(45.));
        assert_eq!(up(60.), ALTITUDE);
        // With nowhere to land it stays up.
        flight.air.as_mut().unwrap().base = None;
        assert_eq!(
            height(&world, &flight.air.unwrap(), Vec2::ZERO, None),
            ALTITUDE
        );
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
    fn it_leans_further_the_harder_it_turns_and_does_not_waver() {
        assert_eq!(lean(0.0, None), None);
        assert_eq!(lean(-15.0, None), Some(0));
        assert_eq!(lean(31.0, None), Some(1));
        // About halfway between two banks it stays at the one it has.
        for now in [None, Some(0)] {
            assert_eq!(lean(BANKS[0] / 2.0 + 0.5, now), now);
            assert_eq!(lean(BANKS[0] / 2.0 - 0.5, now), now);
        }
        for now in [Some(0), Some(1)] {
            assert_eq!(lean(24.5, now), now);
            assert_eq!(lean(23.5, now), now);
        }
        assert_eq!(lean(1.0, Some(1)), None);
    }

    /// A match with whatever a test puts in it, and what draws aircraft.
    struct Sky {
        app: App,
        tick: u64,
        heard: Vec<Cue>,
    }

    /// The planes of a test's squadrons.
    const BIPLANES: Look = (Culture::European, 3);

    impl Sky {
        fn new() -> Self {
            Self::over(shared::MapKind::Open)
        }

        fn over(map: shared::MapKind) -> Self {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
                .init_asset::<Image>()
                .init_resource::<PlayerCultures>()
                .init_resource::<SelectionState>()
                .insert_resource(State::new(GameState::InGame))
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                    std::time::Duration::from_millis(50),
                ))
                .add_message::<WorldSound>()
                .insert_non_send(SimSession::default())
                .add_systems(Update, (make_planes, fly, bring_down, park).chain());
            let setup = shared::SkirmishSetup { map, ..default() };
            let mut session = app.world_mut().non_send_mut::<SimSession>();
            session.info = Some(crate::session::MatchInfo::new(1, &setup, default()));
            session.alpha = 1.0;
            Self {
                app,
                tick: 0,
                heard: Vec::new(),
            }
        }

        /// With the sheets of the [`BIPLANES`] here, but for what is on them.
        fn with_art() -> Self {
            let mut sky = Self::new();
            let world = sky.app.world_mut();
            world.run_system_once(load_art_assets).unwrap();
            let server = world.resource::<AssetServer>().clone();
            let mut layouts = Assets::<TextureAtlasLayout>::default();
            let mut art = world.resource_mut::<ArtAssets>();
            let need = Need::Unit(UnitType::Squadron, BIPLANES.0, BIPLANES.1.into());
            art.load_now(&[need].into(), &server, &mut layouts);
            let clips = Self::CLIPS.map(|anim| {
                let look = art_of(Some(&*art), BIPLANES).expect("they were asked for");
                look.anim(anim).layers.clone()
            });
            for layers in &clips {
                art.arrive(layers);
            }
            sky
        }

        const CLIPS: [CitizenAnim; 6] = [
            CitizenAnim::Fly,
            CitizenAnim::Left,
            CitizenAnim::Right,
            CitizenAnim::Idle,
            CitizenAnim::Spin,
            CitizenAnim::Wreck,
        ];

        /// The clip, the row and the column that `plane` is drawn from.
        fn picture(&self, plane: Plane) -> (CitizenAnim, usize, usize) {
            let world = self.app.world();
            let art = art_of(world.get_resource::<ArtAssets>(), BIPLANES).unwrap();
            let sprite = world.get::<Sprite>(plane.body).unwrap();
            let mut clips = Self::CLIPS.into_iter();
            let anim = clips
                .find(|&anim| art.anim(anim).layers.base == sprite.image)
                .expect("one of its sheets");
            let sheet = art.anim(anim);
            let index = sprite.texture_atlas.as_ref().unwrap().index;
            let mut cells = (0..8).flat_map(|row| (0..sheet.frames).map(move |step| (row, step)));
            let (row, step) = cells
                .find(|&(row, step)| {
                    atlas_index(row, step, sheet.frames, sheet.directions) == index
                })
                .unwrap();
            (anim, row, step)
        }

        /// The only squadron there is.
        fn squadron(&mut self) -> &Squadron {
            let world = self.app.world_mut();
            world.query::<&Squadron>().single(world).unwrap()
        }

        /// What is held by the first of these, which holds the next, as all
        /// of them together place it.
        fn held<const N: usize>(&self, parts: [Entity; N]) -> Mat4 {
            let world = self.app.world();
            let parts = parts.map(|part| world.get::<Transform>(part).unwrap().to_matrix());
            parts.into_iter().product()
        }

        /// The root of a squadron's visual, as `spawn_visual` makes it.
        fn root(&mut self, of: &EntitySnapshot) {
            let at = place_of(of);
            let z = layers::AIRCRAFT - (at.x + at.y) * 1e-5;
            let place = grid_to_screen(at.x, at.y).extend(z);
            let world = self.app.world_mut();
            spawn_root(&mut world.commands(), of, true, place);
            world.flush();
        }

        fn show(&mut self, entities: impl IntoIterator<Item = EntitySnapshot>) {
            self.tick += 1;
            let mut now = WorldSnapshot::new(self.tick);
            now.entities = entities.into_iter().collect();
            let mut session = self.app.world_mut().non_send_mut::<SimSession>();
            session.previous = session.current.replace(now);
            self.app.update();
            let mut sounds = self.app.world_mut().resource_mut::<Messages<WorldSound>>();
            self.heard.extend(sounds.drain().map(|sound| sound.cue));
        }

        fn count<T: Component>(&mut self) -> usize {
            let world = self.app.world_mut();
            world.query::<&T>().iter(world).count()
        }
    }

    fn flight(id: u64, phase: AirPhase, at: Vec2, hp: u32) -> EntitySnapshot {
        let mut planes = squadron(id, 1, phase);
        planes.position = [at.x, 0., at.y];
        planes.health = Some((hp, 150));
        planes
    }

    fn headed(flight: &mut EntitySnapshot, degrees: f32) {
        let way = Vec2::from_angle(degrees.to_radians());
        flight.air.as_mut().unwrap().heading = way.into();
    }

    #[test]
    fn the_leader_uses_its_own_stand_and_patrols_stay_up_over_home() {
        let mut sky = Sky::with_art();
        let base = Vec2::new(40., 0.);
        let at = |phase| {
            [
                airfield(1, base.x),
                flight(2, AirPhase::Ready, base, 150),
                flight(3, phase, base, 150),
            ]
        };
        sky.root(&at(AirPhase::Ready)[2]);
        sky.show(at(AirPhase::Ready));
        sky.app.world_mut().non_send_mut::<SimSession>().tick_rate = 20;
        sky.app.world_mut().non_send_mut::<SimSession>().alpha = 0.;
        sky.show(at(AirPhase::Covering));
        let check_stand = |sky: &mut Sky| {
            let squadron = sky.squadron();
            let [leader, ..] = squadron.planes;
            let plane = [squadron.flat[0], squadron.turned[0], leader.body];
            assert_eq!(sky.picture(leader).0, CitizenAnim::Idle);
            let point = sky.held(plane).transform_point3(Vec3::ZERO).xy();
            assert!(screen_to_grid(point).distance(STANDS[1].0) < 0.001);
            let [_, one, two] = sky.squadron().stations.unwrap();
            assert_eq!([one.opacity, two.opacity], [0., 0.]);
        };
        check_stand(&mut sky);
        sky.app.world_mut().non_send_mut::<SimSession>().alpha = 1.;
        for _ in 0..2 {
            sky.show(at(AirPhase::Covering));
        }
        let [lead, one, two] = sky.squadron().stations.unwrap();
        assert!(lead.lift > one.lift && one.lift > two.lift);
        assert!(one.opacity > 0. && one.opacity < 1. && two.opacity == 0.);
        for _ in 0..20 {
            sky.show(at(AirPhase::Covering));
        }
        for phase in [
            AirPhase::Covering,
            AirPhase::Intercepting,
            AirPhase::Raiding,
        ] {
            sky.show(at(phase));
            for station in sky.squadron().stations.unwrap() {
                assert_eq!((station.lift, station.opacity), (ALTITUDE, 1.));
            }
        }
        sky.show(at(AirPhase::Returning));
        check_stand(&mut sky);
        sky.show(at(AirPhase::Rearming));
        assert!(sky.squadron().stations.is_none());
        assert_eq!(sky.count::<Shot>(), 0);
    }

    #[test]
    fn a_seek_does_not_launch_the_patrol_again() {
        let mut sky = Sky::new();
        sky.root(&squadron(2, 1, AirPhase::Ready));
        let at = |phase| [airfield(1, 0.), squadron(2, 1, phase)];
        sky.show(at(AirPhase::Ready));
        sky.show(at(AirPhase::Covering));
        assert!(sky.squadron().stations.unwrap()[0].lift < ALTITUDE);
        sky.tick += JUMP;
        sky.show(at(AirPhase::Covering));
        assert_eq!(sky.squadron().stations.unwrap()[0].lift, ALTITUDE);
        sky.tick = 1;
        sky.show(at(AirPhase::Covering));
        assert_eq!(sky.squadron().stations.unwrap()[0].lift, ALTITUDE);
    }

    #[test]
    fn all_three_bombs_start_on_surviving_aircraft_even_between_snapshots() {
        let mut sky = Sky::with_art();
        // Root and latest snapshot are intentionally at different places.
        let drawn = Vec2::new(25., 3.);
        sky.root(&flight(2, AirPhase::Raiding, drawn, 150));
        for (hp, n) in [(150, 3), (90, 2), (40, 1)] {
            let mut shooter = flight(2, AirPhase::Raiding, drawn + Vec2::X * 0.4, hp);
            headed(&mut shooter, 38.);
            sky.show([shooter.clone()]);
            let air = shooter.air.unwrap();
            for k in 0..3 {
                let wing = k % n;
                let fallback = bomb_offset(&shooter, &air, k, None);
                assert_eq!(fallback, Vec2::from(air.heading).rotate(FORMATION[wing]));
                let squadron = sky.squadron();
                let release = bomb_offset(&shooter, &air, k, Some(squadron));
                let from = place_of(&shooter) + release - drawn;
                let sprite = [
                    squadron.flat[0],
                    squadron.turned[0],
                    squadron.planes[wing].body,
                ];
                let at = sky.held(sprite).transform_point3(Vec3::ZERO).xy();
                let bomb = grid_to_screen(from.x, from.y) + Vec2::Y * ALTITUDE;
                assert!(at.distance(bomb) < 0.001, "{hp} HP, bomb {k}: {at}, {bomb}");
            }
        }
    }

    #[test]
    fn wingmen_follow_the_leaders_bank_and_hold_it_on_pause() {
        let mut sky = Sky::new();
        let mut planes = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 150);
        sky.root(&planes);
        sky.show([planes.clone()]);
        headed(&mut planes, 12.);
        sky.show([planes]);
        let bank = sky.squadron().bank;
        assert!(bank[0] > bank[1] && bank[1] > bank[2] && bank[2] > 0.);
        sky.app.insert_resource(State::new(GameState::Paused));
        sky.app.update();
        assert_eq!(sky.squadron().bank, bank);
    }

    #[test]
    fn planes_and_their_shadows_point_the_way_the_map_shows_them_flying() {
        let mut sky = Sky::with_art();
        let mut planes = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 150);
        sky.root(&planes);
        for degrees in (0..360).step_by(7) {
            headed(&mut planes, degrees as f32);
            // So long after that it isn't turning.
            sky.tick += 1000;
            sky.show([planes.clone()]);
            let heading = Vec2::from(planes.air.unwrap().heading);
            let ahead = grid_to_screen(heading.x, heading.y);

            let squadron = sky.squadron();
            let [flat, under] = squadron.flat;
            let [turned, turning] = squadron.turned;
            let (leader, shade) = (squadron.planes[0], squadron.shadows[0]);
            let (anim, row, step) = sky.picture(leader);
            assert_eq!(anim, CitizenAnim::Fly);
            // Its nose in that picture, and where that is on the map.
            let drawn = Vec2::from_angle((row * STEPS + step) as f32 * TAU / 32.0);
            let plane = sky.held([flat, turned, leader.body]);
            let nose = plane.transform_vector3(grid_to_screen(drawn.x, drawn.y).extend(0.0));
            assert!(
                nose.truncate().distance(ahead) < 0.02,
                "{degrees}: {nose} {ahead}"
            );
            // A shadow's is along x.
            let shadow = sky.held([under, turning, shade]);
            let nose = shadow.transform_vector3(Vec3::X).truncate();
            assert!(nose.distance(ahead) < 0.02, "{degrees}: {nose} {ahead}");
            // It is right under its plane, and the leader is ahead of the
            // others.
            let up = plane.transform_point3(Vec3::ZERO).truncate();
            let down = shadow.transform_point3(Vec3::ZERO).truncate();
            assert!((up - down).distance(Vec2::Y * ALTITUDE) < 0.02);
            let place = screen_to_grid(down);
            assert!((place.dot(heading) - FORMATION[0].x).abs() < 0.1, "{place}");
        }
    }

    #[test]
    fn a_plane_is_drawn_from_the_picture_of_its_heading_and_its_turn() {
        let mut sky = Sky::with_art();
        let mut planes = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 150);
        sky.root(&planes);
        let mut fly = |sky: &mut Sky, degrees: f32| {
            headed(&mut planes, degrees);
            sky.show([planes.clone()]);
            let leader = sky.squadron().planes[0];
            sky.picture(leader)
        };
        // 45 degrees, and a step of 11 more.
        assert_eq!(fly(&mut sky, 58.), (CitizenAnim::Fly, 1, 1));
        // Round to its left as hard as it can, once and a bit: the steeper
        // bank has the second half of the row.
        let turns = |turn: usize| 58. + 5.8 * turn as f32;
        let last = (1..=60).map(|turn| fly(&mut sky, turns(turn))).last();
        assert_eq!(turns(60) - 360., 46.);
        assert_eq!(last, Some((CitizenAnim::Left, 1, STEPS)));
        // Back again, to its right.
        let last = (0..60).rev().map(|turn| fly(&mut sky, turns(turn))).last();
        assert_eq!(last, Some((CitizenAnim::Right, 1, STEPS + 1)));
        // It comes level once it flies straight.
        let last = (0..60).map(|_| fly(&mut sky, 58.)).last();
        assert_eq!(last, Some((CitizenAnim::Fly, 1, 1)));
    }

    #[test]
    fn the_shadow_of_a_falling_plane_stays_under_it_on_the_ground() {
        let mut sky = Sky::with_art();
        let mut planes = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 150);
        headed(&mut planes, 200.);
        sky.root(&planes);
        sky.show([planes]);
        for _ in 0..40 {
            sky.show([]);
            let world = sky.app.world_mut();
            let mut falling = world.query_filtered::<Entity, With<Shot>>();
            let falling: Vec<Entity> = falling.iter(world).collect();
            assert_eq!(falling.len(), PLANES);
            for plane in falling {
                let shot = sky.app.world().get::<Shot>(plane).unwrap();
                let [flat, turned] = shot.shadow;
                let place = sky.held([plane, flat]).transform_point3(Vec3::ZERO);
                let ground = grid_to_screen(shot.grid.x, shot.grid.y);
                assert!(place.truncate().distance(ground) < 0.02, "{place} {ground}");
                assert!((place.z - SHADOWS).abs() < 1e-4, "{place}");
                let nose = sky.held([plane, flat, turned]).transform_vector3(Vec3::X);
                let way = Vec2::from_angle(shot.angle);
                let ahead = grid_to_screen(way.x, way.y);
                assert!(nose.truncate().distance(ahead) < 0.02, "{nose} {ahead}");
            }
        }
    }

    #[test]
    fn a_falling_plane_trails_smoke_without_a_gap_however_few_the_frames() {
        for ms in [200, 16] {
            let mut sky = Sky::new();
            let frame = std::time::Duration::from_millis(ms);
            sky.app
                .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(frame));
            // The last plane of its squadron.
            let plane = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 20);
            sky.root(&plane);
            sky.show([plane]);
            for _ in 0..1800 / ms {
                sky.show([]);
            }
            let world = sky.app.world_mut();
            assert_eq!(world.query::<&Shot>().iter(world).count(), 1, "still falls");
            let mut puffs = world.query_filtered::<&Transform, With<Effect>>();
            let puffs: Vec<Vec2> = puffs.iter(world).map(|at| at.translation.xy()).collect();
            // Down it goes by 86 px and more than that along the ground.
            let way = puffs[0].distance(puffs[puffs.len() - 1]);
            assert!(way > 200., "{way}");
            let gaps = puffs.windows(2).map(|two| two[0].distance(two[1]));
            let widest = gaps.fold(0., f32::max);
            // The puffs are over 50 px across.
            assert!(widest < 25., "{widest} px at {ms} ms a frame");
            assert!(puffs.len() < 50, "{} at {ms} ms a frame", puffs.len());
        }
    }

    #[test]
    fn one_that_falls_into_the_sea_leaves_nothing_there() {
        let mut sky = Sky::over(shared::MapKind::EastWest);
        // Open water, as far as it can fall.
        let session = sky.app.world().non_send::<SimSession>();
        let map = session.info.as_ref().unwrap().map();
        let sea = |x: i32| {
            let mut round = (-12..=12).flat_map(|z| (-12..=12).map(move |off| (x + off, z)));
            round.all(|(x, z)| !map.is_land(x as f32, z as f32))
        };
        let x = (-100..100).find(|&x| sea(x)).expect("a sea in the middle");
        let at = Vec2::new(x as f32, 0.);
        let whole = flight(2, AirPhase::Raiding, at, 150);
        let last = flight(3, AirPhase::Raiding, at, 20);
        sky.root(&whole);
        sky.root(&last);
        sky.show([whole, last]);
        // One of the first's planes is shot down, and the second's only one.
        for _ in 0..60 {
            sky.show([flight(2, AirPhase::Raiding, at, 90)]);
        }
        assert_eq!((sky.count::<Shot>(), sky.count::<Wreck>()), (0, 0));
        assert_eq!(sky.heard, [Cue::ShotDown, Cue::Splash]);
    }

    #[test]
    fn planes_fall_as_they_are_shot_down_and_not_as_a_squadron_takes_off() {
        let mut sky = Sky::new();
        let shot = |phase, hp| [airfield(1, 0.), flight(2, phase, Vec2::new(30., 0.), hp)];
        sky.root(&shot(AirPhase::Raiding, 150)[1]);
        // Seen whole, and then at home with two planes, as after a jump in a
        // replay. None has been shot down as those two take off.
        sky.show(shot(AirPhase::Raiding, 150));
        sky.show(shot(AirPhase::Ready, 60));
        sky.show(shot(AirPhase::Raiding, 60));
        assert_eq!(sky.count::<Shot>(), 0);
        // One is, and then the last.
        sky.show(shot(AirPhase::Raiding, 40));
        assert_eq!(sky.count::<Shot>(), 1);
        sky.show([airfield(1, 0.)]);
        assert_eq!(sky.count::<Shot>(), 2);
        // Down they come, with a bang each, and lie there for a while.
        for _ in 0..60 {
            sky.show([airfield(1, 0.)]);
        }
        assert_eq!((sky.count::<Shot>(), sky.count::<Wreck>()), (0, 2));
        // The end of a squadron is one sound, fall and crash. A plane of one
        // that flies on is heard as it hits the ground.
        assert_eq!(sky.heard, [Cue::ShotDown, Cue::Blast]);
        for _ in 0..(LIES / 0.05) as usize {
            sky.show([airfield(1, 0.)]);
        }
        assert_eq!(sky.count::<Wreck>(), 0);
        // Nothing is left of them.
        assert_eq!(sky.count::<TeamLayer>(), PLANES, "but its root's");
    }

    #[test]
    fn what_holds_a_squadron_together_is_not_drawn_itself() {
        let mut sky = Sky::new();
        let planes = flight(2, AirPhase::Covering, Vec2::new(30., 0.), 150);
        sky.root(&planes);
        sky.show([planes]);
        let world = sky.app.world_mut();
        let mut roots = world.query::<(&Squadron, &RenderLayers)>();
        let (squadron, layers) = roots.single(world).unwrap();
        assert!(!layers.intersects(&RenderLayers::default()));
        let planes = squadron.planes.map(|plane| [plane.body, plane.team]);
        for part in planes.into_iter().flatten().chain(squadron.shadows) {
            assert!(world.get::<RenderLayers>(part).is_none());
        }
    }

    #[test]
    fn replay_changes_the_speed_of_a_fall_and_drops_it_on_a_seek() {
        let mut sky = Sky::new();
        let at = Vec2::new(30., 0.);
        let plane = |hp| flight(2, AirPhase::Covering, at, hp);
        sky.root(&plane(150));
        sky.show([plane(150)]);
        let mut session = sky.app.world_mut().non_send_mut::<SimSession>();
        session.watching = crate::replay::tests::short_replay().watching;
        session.watching.as_mut().unwrap().speed = 2;
        drop(session);
        sky.show([plane(90)]);
        let speed = |sky: &mut Sky| {
            let w = sky.app.world_mut();
            w.query::<&Shot>().single(w).unwrap().down
        };
        // A 50 ms frame at double speed.
        assert!((speed(&mut sky) - 6.9).abs() < 1e-5);
        sky.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .watching
            .as_mut()
            .unwrap()
            .paused = true;
        sky.app.update();
        assert!((speed(&mut sky) - 6.9).abs() < 1e-5);
        sky.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .show(WorldSnapshot::new(3), true);
        sky.app.update();
        assert_eq!((sky.count::<Shot>(), sky.count::<Wreck>()), (0, 0));
        assert!(sky
            .app
            .world()
            .resource::<Messages<WorldSound>>()
            .is_empty());
    }

    #[test]
    fn no_plane_falls_for_what_a_replay_jumped_over() {
        let mut sky = Sky::new();
        let at = Vec2::new(30., 0.);
        let shown = |hp| [flight(2, AirPhase::Covering, at, hp)];
        sky.root(&shown(150)[0]);
        sky.show(shown(150));
        // Ahead to where it has one plane left, and back to where it had two.
        sky.tick += 5000;
        sky.show(shown(40));
        sky.show(shown(150));
        sky.tick -= 3000;
        sky.show(shown(90));
        assert_eq!((sky.count::<Shot>(), sky.heard.len()), (0, 0));
        // From there on it is watched again.
        sky.show(shown(40));
        assert_eq!(sky.count::<Shot>(), 1);
    }

    #[test]
    fn no_wreck_lies_in_a_building() {
        let mut sky = Sky::new();
        sky.show([airfield(1, 30.)]);
        let session = sky.app.world().non_send::<SimSession>();
        assert!(built_on(session, Vec2::new(30., 0.)));
        assert!(built_on(session, Vec2::new(27.4, 2.5)));
        assert!(!built_on(session, Vec2::new(26.5, 0.)));
    }

    #[test]
    fn the_nearer_plane_is_drawn_over_the_other_with_its_colours_between() {
        let mut sky = Sky::new();
        let mut flights: Vec<_> = (0..4)
            .map(|i| {
                let at = Vec2::new(30.0 + i as f32 * 0.7, -(i as f32) * 0.4);
                flight(2 + i, AirPhase::Covering, at, 150)
            })
            .collect();
        for flight in &flights {
            sky.root(flight);
        }
        for turn in 0..32 {
            for flight in &mut flights {
                let way = Vec2::from_angle(turn as f32 * TAU / 32.0);
                flight.air.as_mut().unwrap().heading = way.into();
            }
            sky.show(flights.iter().cloned());
            let world = sky.app.world_mut();
            let mut squadrons = world.query::<(&SimVisual, &Transform, &Squadron)>();
            // Where each is over the ground, and how deep it is drawn.
            let mut planes: Vec<(f32, f32)> = Vec::new();
            for (visual, root, squadron) in squadrons.iter(world) {
                let at = flights.iter().find(|f| f.id == visual.sim_id).unwrap();
                let heading = Vec2::from(at.air.unwrap().heading);
                for plane in squadron.planes {
                    let own = world.get::<Transform>(plane.body).unwrap().translation;
                    let at = place_of(at) + heading.rotate(own.truncate());
                    planes.push((at.x + at.y, root.translation.z + own.z));
                }
            }
            assert_eq!(planes.len(), 4 * PLANES);
            planes.sort_by(|a, b| b.0.total_cmp(&a.0));
            for pair in planes.windows(2) {
                let gap = pair[1].1 - pair[0].1;
                let level = pair[0].0 - pair[1].0 < 1e-3;
                assert!(level || gap > COLOURS * 1.5, "{turn}: {pair:?}");
            }
        }
    }

    #[test]
    fn a_plane_stands_on_the_apron_for_each_squadron_at_home() {
        let mut sky = Sky::new();
        let base = airfield(1, 0.);
        let world = sky.app.world_mut();
        let root = world
            .spawn(SimVisual {
                sim_id: base.id,
                kind: base.entity_type,
                revealed: true,
                pick: Rect::default(),
                occludes: true,
            })
            .id();
        Apron::lay(&mut world.commands(), root, base.owner);
        world.flush();
        let at_home = |sky: &mut Sky, phases: &[AirPhase]| {
            let squadrons = phases.iter().zip(2..);
            let squadrons = squadrons.map(|(&phase, id)| squadron(id, 1, phase));
            sky.show([airfield(1, 0.)].into_iter().chain(squadrons));
            let apron = sky.app.world().get::<Apron>(root).unwrap();
            apron.looks.map(|look| look.is_some())
        };
        use AirPhase::*;
        assert_eq!(at_home(&mut sky, &[]), [false; 3]);
        assert_eq!(at_home(&mut sky, &[Ready, Rearming]), [true, true, false]);
        // Each has its own place: the others stay where they are.
        assert_eq!(
            at_home(&mut sky, &[Ready, Raiding, Rearming]),
            [true, false, true]
        );
        // Another match that is loaded at the very same tick has its own.
        sky.tick -= 1;
        sky.app.world_mut().non_send_mut::<SimSession>().seed = 7;
        assert_eq!(at_home(&mut sky, &[Raiding, Ready]), [false, true, false]);
        // Out of sight, an airfield doesn't say who is at home.
        let world = sky.app.world_mut();
        world.get_mut::<SimVisual>(root).unwrap().revealed = false;
        assert_eq!(at_home(&mut sky, &[Ready, Ready, Ready]), [false; 3]);
    }

    #[test]
    fn its_planes_are_over_everything_but_the_fog_and_their_shadows_under() {
        assert!(layers::AIRCRAFT > layers::SILHOUETTE && layers::AIRCRAFT < layers::FOG);
        assert!(SHADOWS > layers::GROUND_DECAL && SHADOWS < layers::OBJECTS);
    }
}
