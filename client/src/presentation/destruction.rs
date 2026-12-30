//! Cosmetic building damage. Fire sites follow opaque patches of each
//! building's own art. Only a revealed, completed structure that disappears
//! from the snapshot can leave debris. Redraws and site cancellations cannot.

mod fracture;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use bevy::sprite::Anchor;
use bevy::sprite_render::AlphaMode2d;
use fracture::Fracture;
use shared::{BuildingType, EntityId, EntityType, PlayerId};

use super::{effect_step, SimVisual, VisualMap};
use crate::fog::FogOfWar;
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::iso::{grid_to_screen, TILE_W};
use crate::overlays::TeamLayer;
use crate::render::activity::{Colours, GunLayer};
use crate::render::layers;
use crate::render::pictures::{Cover, Covers};
use crate::session::SimSession;
use crate::sound::{Cue, WorldSound};

const SMOKE: f32 = 0.75;
const FIRE: f32 = 0.50;
const CRITICAL: f32 = 0.25;
const FALL: f32 = 1.36;
const CLEAR: f32 = 8.;

/// The footing piles up under the first collapsing courses. Both the
/// plinth and the projected diamond stay fixed as the debris settles.
fn debris_alpha(t: f32) -> f32 {
    let p = ((t - 0.12) / 0.33).clamp(0., 1.);
    p * p * (3. - 2. * p) * ((CLEAR - t) / 2.).clamp(0., 1.)
}

#[derive(Default, Resource)]
pub(super) struct DamageArt(Option<Handle<Image>>);

impl DamageArt {
    pub(super) fn load(&mut self, server: &AssetServer) -> Handle<Image> {
        self.0
            .get_or_insert_with(|| {
                server
                    .load_builder()
                    .with_settings(|s: &mut ImageLoaderSettings| {
                        s.asset_usage = RenderAssetUsages::RENDER_WORLD
                    })
                    .load("sprites/destruction.png")
            })
            .clone()
    }
}

// Row layout in tools/art/destruction/bake.py. Clip cells are square.
pub(super) fn frame(top: u32, size: u32, n: u32) -> Rect {
    let cols = 2048 / size;
    let x = n % cols * size;
    let y = top + n / cols * size;
    Rect::new(x as f32, y as f32, (x + size) as f32, (y + size) as f32)
}

#[derive(Component)]
pub(super) struct Structure {
    width: f32,
    fires: Vec<Entity>,
}

impl Structure {
    pub(super) fn new(tiles: u32) -> Self {
        Self {
            width: tiles as f32 * TILE_W,
            fires: Vec::new(),
        }
    }
}

/// Search a short horizontal band for opaque shoulders on both sides of
/// the ignition point. This skips cutout sky, spires, flags and ground shadow.
fn ignition(cover: &Cover, at: Vec2) -> Option<Vec2> {
    let UVec2 { x: w, y: h } = cover.size();
    if w < 16 || h < 16 {
        return None;
    }
    let opaque = |x, y| cover.solid(x, y);
    let rx = (w / 29).max(2);
    let ry = (h / 30).max(2);
    let mut best = None;
    let mut distance = f32::MAX;
    for y in (ry..h - ry).step_by(ry as usize) {
        for x in (rx..w - rx).step_by(rx as usize) {
            let uv = Vec2::new(x as f32 / w as f32, y as f32 / h as f32);
            let d = uv.distance_squared(at);
            if d < distance
                && opaque(x, y)
                && opaque(x - rx, y)
                && opaque(x + rx, y)
                && opaque(x, y - ry)
                && opaque(x, y + ry)
            {
                best = Some(uv);
                distance = d;
            }
        }
    }
    best
}

#[derive(Component)]
pub(super) struct Plume(u32);

fn burns(hp: f32, tiles: f32) -> &'static [bool] {
    if hp > SMOKE {
        &[]
    } else if hp > FIRE {
        &[false]
    } else if tiles <= 1. {
        &[true]
    } else if hp > CRITICAL {
        &[true, false]
    } else if tiles <= 2. {
        &[true, true]
    } else {
        &[true, true, true, false]
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn scorch(
    mut commands: Commands,
    map: Res<VisualMap>,
    mut atlas: ResMut<DamageArt>,
    server: Res<AssetServer>,
    covers: Res<Covers>,
    mut buildings: Query<(
        Entity,
        &SimVisual,
        &Anchor,
        &mut Structure,
        &mut Sprite,
        &ViewVisibility,
    )>,
    mut plumes: Query<(&Plume, &mut Sprite), Without<Structure>>,
    mut elapsed: Local<f32>,
    state: Res<State<GameState>>,
    time: Res<Time>,
    session: NonSend<SimSession>,
) {
    *elapsed = (*elapsed + effect_step(state.get(), &session, time.delta_secs())) % 1.7;
    let frame_no = (*elapsed * 32. / 1.7) as u32;
    let covers = covers.read();
    for (root, visual, anchor, mut structure, mut base, on_screen) in &mut buildings {
        let Some(view) = map
            .entities
            .get(&visual.sim_id)
            .and_then(|link| link.building_view)
        else {
            continue;
        };
        if !view.revealed {
            continue;
        }
        if view.hide_post || view.construction.is_some() || view.health > SMOKE {
            if !structure.fires.is_empty() {
                for id in structure.fires.drain(..) {
                    commands.entity(id).despawn();
                }
            }
            let clean = Color::WHITE.with_alpha(base.color.alpha());
            if base.color != clean {
                base.color = clean;
            }
            continue;
        }
        if !on_screen.get() && structure.fires.is_empty() {
            continue;
        }
        let stages = burns(view.health, structure.width / TILE_W);
        let soot = ((SMOKE - view.health) / SMOKE).clamp(0., 1.);
        let tint = Color::srgb(1. - 0.32 * soot, 1. - 0.39 * soot, 1. - 0.42 * soot)
            .with_alpha(base.color.alpha());
        if base.color != tint {
            base.color = tint;
        }
        while structure.fires.len() > stages.len() {
            commands.entity(structure.fires.pop().unwrap()).despawn();
        }
        if stages.is_empty() || !on_screen.get() {
            continue;
        }
        let Some(cover) = covers.get(&base.image.id()) else {
            continue;
        };
        let Some(size) = base.custom_size else {
            continue;
        };
        let scale = (structure.width * 0.42).clamp(40., 110.);
        for (i, &lit) in stages.iter().enumerate() {
            let rect = |phase| {
                Some(frame(
                    if lit { 1280 } else { 1024 },
                    128,
                    (frame_no + phase) % 32,
                ))
            };
            let width = scale * [1., 0.79, 0.94, 0.82][i];
            if let Some(&id) = structure.fires.get(i) {
                if let Ok((plume, mut sprite)) = plumes.get_mut(id) {
                    let next = rect(plume.0);
                    if sprite.rect != next {
                        sprite.rect = next;
                    }
                }
                continue;
            }
            let phase = ((visual.sim_id.0 % 32) as u32 * 7 + i as u32 * 11) % 32;
            let (u, v) = [(0.45, 0.32), (0.21, 0.55), (0.76, 0.48), (0.52, 0.71)][i];
            let Some(uv) = ignition(cover, Vec2::new(u, v)) else {
                break;
            };
            let offset = (Vec2::new(uv.x, 1. - uv.y) - Vec2::splat(0.5) - anchor.0) * size;
            let child = commands
                .spawn((
                    Plume(phase),
                    Sprite {
                        image: atlas.load(&server),
                        rect: rect(phase),
                        custom_size: Some(Vec2::splat(width)),
                        ..default()
                    },
                    Anchor(Vec2::new(0., -0.33)),
                    Transform::from_translation(offset.extend(0.0003 + i as f32 * 0.0001)),
                    ChildOf(root),
                ))
                .id();
            structure.fires.push(child);
        }
    }
}

/// The handoff from the living building to the short-lived falling pieces.
#[derive(Component)]
pub(crate) struct Falling {
    grid: Vec2,
    owner: Option<PlayerId>,
    kind: BuildingType,
    id: EntityId,
}

impl Falling {
    pub(super) fn from_link(id: EntityId, link: &super::VisualLink) -> Option<Self> {
        let EntityType::Building(kind) = link.kind else {
            return None;
        };
        let view = link.building_view?;
        if kind.is_wonder() || !view.revealed || view.hide_post || view.construction.is_some() {
            return None;
        }
        Some(Self {
            grid: view.shown,
            owner: link.owner,
            kind,
            id,
        })
    }
}

#[derive(Component)]
pub(crate) struct Remains {
    elapsed: f32,
    grid: Vec2,
    tiles: f32,
    owner: Option<PlayerId>,
    replay_jump: Option<u32>,
}

#[derive(Component)]
pub(super) enum Cloud {
    Dust,
    Mount {
        center: Vec2,
        tilt: f32,
    },
    Ember {
        start: Vec2,
        landing: f32,
        phase: u32,
        lit: bool,
    },
}

impl Cloud {
    fn animate(&self, t: f32, sprite: &mut Sprite, transform: &mut Transform) -> bool {
        match *self {
            Self::Dust => {
                if t >= FALL {
                    return false;
                }
                sprite.rect = Some(frame(0, 256, ((t / FALL) * 32.) as u32));
            }
            Self::Mount { center, tilt } => {
                if t >= 0.62 {
                    return false;
                }
                // The barrel and its paint have different crops. Rotate
                // both centres around the same pivot at the foot of the gun.
                let p = ((t - 0.1) / 0.4).clamp(0., 1.).powi(2);
                let angle = p * tilt;
                let at = Rot2::radians(angle) * center - Vec2::Y * (14. * p);
                transform.translation.x = at.x;
                transform.translation.y = at.y;
                transform.rotation = Quat::from_rotation_z(angle);
                sprite.color.set_alpha(((0.62 - t) / 0.20).clamp(0., 1.));
            }
            Self::Ember {
                start,
                landing,
                phase,
                lit,
            } => {
                let life = 2.65 + phase as f32 * 0.045;
                if t >= life {
                    return false;
                }
                let p = ((t - 0.18) / 0.48).clamp(0., 1.).powi(2);
                transform.translation.x = start.x * (1. - p * 0.29);
                transform.translation.y = start.y.lerp(landing, p);
                let scale = (1. - 0.62 * p) * (1. - 0.28 * t / life);
                transform.scale = Vec3::splat(scale);
                let row = if lit && t < life * 0.60 { 1280 } else { 1024 };
                sprite.rect = Some(frame(row, 128, (phase + (t * 32. / 1.7) as u32) % 32));
                sprite.color.set_alpha(((life - t) * 1.4).min(1.));
            }
        }
        true
    }
}

/// Play moved from one tick to the next. A seek, a capture or a load shows
/// one snapshot as both the last world and the next, so a building that is
/// simply gone did not fall.
fn in_play(session: &SimSession) -> bool {
    session
        .previous
        .as_ref()
        .zip(session.current.as_ref())
        .is_some_and(|(before, now)| before.tick != now.tick)
}

fn timber(kind: BuildingType) -> bool {
    use BuildingType::*;
    matches!(
        kind,
        Farm | LumberCamp | LumberMill | Stable | Barracks | Dockyard | Market | Mine
    )
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn collapse(
    mut commands: Commands,
    mut atlas: ResMut<DamageArt>,
    server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ColorMaterial>>,
    fallen: Query<
        (
            Entity,
            &Falling,
            &Transform,
            &Sprite,
            &Anchor,
            Option<&Structure>,
            Option<&Children>,
        ),
        Without<crate::arrows::AwaitStone>,
    >,
    team: Query<&Sprite, With<TeamLayer>>,
    plumes: Query<(&Sprite, &Transform), With<Plume>>,
    guns: Query<(&Sprite, &Transform, &Visibility, Has<Colours>), With<GunLayer>>,
    fog: Option<Res<FogOfWar>>,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
    mut sounds: MessageWriter<WorldSound>,
) {
    for (root, fall, transform, sprite, anchor, structure, children) in &fallen {
        commands.entity(root).despawn();
        if session
            .watching
            .as_ref()
            .is_some_and(|p| p.jump_to.is_some() || !in_play(&session))
        {
            continue;
        }
        let p = fall.grid;
        if fog
            .as_deref()
            .is_some_and(|f| !f.shows(selection.active_player, fall.owner, p.x, p.y))
        {
            continue;
        }
        let (Some(structure), Some(size)) = (structure, sprite.custom_size) else {
            continue;
        };
        // Heard once, as the pieces leave the building. A seek, a capture
        // or a load has not advanced a tick, so that same fall stays silent.
        if in_play(&session) {
            sounds.write(WorldSound {
                cue: Cue::Collapse,
                position: grid_to_screen(p.x, p.y),
            });
        }
        let sheet = atlas.load(&server);
        let variant = u32::from(timber(fall.kind)) * 2 + (fall.id.0 & 1) as u32;
        let ground = layers::GROUND_DECAL - 0.1;
        let width = structure.width;
        let z = transform.translation.z - ground;
        let rubble = commands
            .spawn((
                Remains {
                    elapsed: 0.,
                    grid: p,
                    tiles: width / TILE_W,
                    owner: fall.owner,
                    replay_jump: session.watching.as_ref().map(|p| p.jumps),
                },
                Sprite {
                    image: sheet.clone(),
                    color: Color::WHITE.with_alpha(0.),
                    rect: Some(frame(1536, 512, variant)),
                    custom_size: Some(Vec2::splat(width * 1.04)),
                    flip_x: fall.id.0 & 2 != 0,
                    ..default()
                },
                Transform::from_translation(transform.translation.truncate().extend(ground)),
            ))
            .id();
        commands.spawn((
            Cloud::Dust,
            Sprite {
                image: sheet,
                // Keep the falling silhouette visible through the dust.
                color: Color::WHITE.with_alpha(0.53),
                rect: Some(frame(0, 256, 0)),
                custom_size: Some(Vec2::splat(width * 1.35)),
                ..default()
            },
            Anchor(Vec2::new(0., -0.12)),
            Transform::from_xyz(0., 0., z + 0.001),
            ChildOf(rubble),
        ));
        // Only inherit the last visible pose, never look up a target or
        // let a late team mask appear by itself after the mount was lost.
        if fall.kind == BuildingType::AntiAirGun {
            let mounted = children
                .into_iter()
                .flatten()
                .filter_map(|id| guns.get(*id).ok())
                .filter(|(layer, _, shown, _)| {
                    **shown != Visibility::Hidden
                        && (layer.image.path().is_none()
                            || server.is_loaded_with_dependencies(layer.image.id()))
                });
            if mounted.clone().any(|(_, _, _, paint)| !paint) {
                for (layer, at, _, paint) in mounted {
                    let center = at.translation.truncate();
                    let tilt = if fall.id.0 & 1 == 0 { -1.05 } else { 1.05 };
                    let depth = z + if paint { 0.00018 } else { 0.00016 };
                    commands.spawn((
                        Cloud::Mount { center, tilt },
                        layer.clone(),
                        Transform::from_translation(center.extend(depth)),
                        ChildOf(rubble),
                    ));
                }
            }
        }
        // Fire descends with the roof. A few embers persist in the wreck.
        for (index, &id) in structure.fires.iter().enumerate() {
            let Ok((flame, at)) = plumes.get(id) else {
                continue;
            };
            let Some(rect) = flame.rect else { continue };
            let origin = at.translation;
            commands.spawn((
                Cloud::Ember {
                    start: origin.truncate(),
                    landing: origin.y.min(width * [0.072, -0.034, 0.012, -0.083][index]),
                    phase: ((rect.min.x as u32 / 128) + (rect.min.y as u32 / 128) * 16) % 32,
                    lit: rect.min.y >= 1280.,
                },
                flame.clone(),
                Anchor(Vec2::new(0., -0.33)),
                Transform::from_xyz(origin.x, origin.y, z + origin.z),
                ChildOf(rubble),
            ));
        }
        let mask = children
            .into_iter()
            .flatten()
            .find_map(|id| team.get(*id).ok());
        let (motion, mesh) = Fracture::new(size, *anchor, width, fall.id.0);
        let mesh = meshes.add(mesh);
        // A recessed, dark copy gives the exposed edges some thickness.
        let interior = materials.add(ColorMaterial {
            texture: Some(sprite.image.clone()),
            color: Color::srgb(0.28, 0.21, 0.16),
            alpha_mode: AlphaMode2d::Blend,
            ..default()
        });
        let mut paint = |layer: &Sprite| {
            MeshMaterial2d(materials.add(ColorMaterial {
                color: layer.color,
                texture: Some(layer.image.clone()),
                alpha_mode: AlphaMode2d::Blend,
                ..default()
            }))
        };
        let mut body = commands.spawn((
            motion,
            Mesh2d(mesh.clone()),
            paint(sprite),
            Transform::from_xyz(0., 0., z),
            ChildOf(rubble),
        ));
        body.with_child((
            Mesh2d(mesh.clone()),
            MeshMaterial2d(interior),
            Transform::from_xyz(1., -width * 0.032, -0.0001),
        ));
        if let Some(mask) = mask {
            body.with_child((
                Mesh2d(mesh),
                paint(mask),
                Transform::from_xyz(0., 0., 0.0001),
            ));
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn settle(
    mut commands: Commands,
    state: Res<State<GameState>>,
    time: Res<Time>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    mut ruins: Query<(Entity, &mut Remains, &mut Sprite, Option<&Children>)>,
    additions: Query<(&SimVisual, &Structure, &Transform), (Added<Structure>, Without<Cloud>)>,
    mut clouds: Query<(&Cloud, &mut Sprite, &mut Transform), Without<Remains>>,
    pieces: Query<(&Fracture, &Mesh2d)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let dt = effect_step(state.get(), &session, time.delta_secs());
    let replay_jump = session.watching.as_ref().map(|p| p.jumps);
    for (entity, mut ruin, mut rubble, children) in &mut ruins {
        ruin.elapsed += dt;
        let t = ruin.elapsed;
        if t >= CLEAR
            || replay_jump != ruin.replay_jump
            || additions.iter().any(|(building, lot, at)| {
                let grid = crate::iso::screen_to_grid(at.translation.truncate());
                building.revealed
                    && (grid - ruin.grid).abs().max_element() + 0.01
                        < 0.5 * (ruin.tiles + lot.width / TILE_W)
            })
            || fog.as_deref().is_some_and(|f| {
                !f.shows(
                    selection.active_player,
                    ruin.owner,
                    ruin.grid.x,
                    ruin.grid.y,
                )
            })
        {
            commands.entity(entity).despawn();
            continue;
        }
        let alpha = debris_alpha(t);
        if rubble.color.alpha() != alpha {
            rubble.color.set_alpha(alpha);
        }
        for &id in children.into_iter().flatten() {
            if let Ok((cloud, mut sprite, mut at)) = clouds.get_mut(id) {
                if !cloud.animate(t, &mut sprite, &mut at) {
                    commands.entity(id).despawn();
                }
            } else if let Ok((motion, mesh)) = pieces.get(id) {
                if t >= fracture::DURATION {
                    commands.entity(id).despawn();
                } else if dt > 0. {
                    if let Some(mut mesh) = meshes.get_mut(&mesh.0) {
                        motion.at(t, &mut mesh);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presentation::{despawn_link, BuildingView, VisualLink};
    use crate::session::SimSession;
    use crate::sound::{Cue, WorldSound};
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    fn link(root: Entity, ring: Entity) -> VisualLink {
        VisualLink {
            root,
            ring,
            footprint: 180.,
            bar: None,
            site: default(),
            bar_height: 100.,
            silhouette: None,
            owner: Some(PlayerId(2)),
            fades: true,
            stand_in: false,
            era: 2,
            kind: EntityType::Building(BuildingType::Castle),
            camped: false,
            building_variant: None,
            building_view: Some(BuildingView {
                shown: Vec2::ZERO,
                construction: None,
                health: 0.2,
                revealed: true,
                selected: false,
                targeted: false,
                show_bar: false,
                hide_post: false,
            }),
        }
    }

    #[test]
    fn only_visible_completed_buildings_fall() {
        let mut castle = link(Entity::PLACEHOLDER, Entity::PLACEHOLDER);
        let eligible = |link: &VisualLink| Falling::from_link(EntityId(4), link).is_some();
        assert!(eligible(&castle));
        castle.building_view.as_mut().unwrap().construction = Some(0.99);
        assert!(!eligible(&castle));
        castle.building_view.as_mut().unwrap().construction = None;
        castle.building_view.as_mut().unwrap().revealed = false;
        assert!(!eligible(&castle));
        castle.building_view.as_mut().unwrap().revealed = true;
        castle.kind = EntityType::Building(BuildingType::GreatPyramid);
        assert!(!eligible(&castle));
        castle.kind = EntityType::Unit(shared::UnitType::Archer);
        assert!(!eligible(&castle));
    }

    #[test]
    fn ignition_skips_sky_thin_flagpoles_and_contact_shadows() {
        let mut pixels = vec![88; 64 * 64 * 4];
        let cover = |pixels: &[u8]| Cover::of(pixels, UVec2::splat(64));
        let aim = Vec2::new(0.5, 0.1);
        let paint = |pixels: &mut Vec<u8>, x: usize, y: usize| {
            pixels[(y * 64usize + x) * 4 + 3] = 255u8;
        };
        for y in 0..64 {
            paint(&mut pixels, 32, y);
        }
        assert!(ignition(&cover(&pixels), aim).is_none());
        for y in 24..40 {
            for x in 10..30 {
                paint(&mut pixels, x, y);
            }
        }
        let hit = ignition(&cover(&pixels), aim).unwrap() * 64.;
        assert!(hit.y >= 26. && hit.x < 29.);
    }

    fn scene() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<ColorMaterial>>()
            .init_resource::<DamageArt>()
            .init_resource::<Covers>()
            .init_resource::<VisualMap>()
            .init_resource::<SelectionState>()
            .insert_resource(State::new(GameState::InGame))
            .add_message::<WorldSound>()
            .insert_non_send(SimSession::default());
        app
    }

    #[test]
    fn a_turning_gun_falls_with_its_trim_and_never_leaves_a_floating_mask() {
        for visible in [true, false] {
            let mut app = scene();
            let w = app.world_mut();
            let pit = w
                .spawn((
                    Falling {
                        grid: Vec2::ZERO,
                        owner: Some(PlayerId(1)),
                        kind: BuildingType::AntiAirGun,
                        id: EntityId(14),
                    },
                    Sprite {
                        custom_size: Some(Vec2::splat(128.)),
                        ..default()
                    },
                    Transform::default(),
                    Anchor::CENTER,
                    Structure::new(2),
                ))
                .id();
            let colors = [Color::WHITE, Color::srgb(0.8, 0.2, 0.1)];
            let cells = [frame(0, 128, 3), frame(0, 128, 8)];
            let centers = [Vec2::new(7.667, 29.333), Vec2::new(7., 29.5)];
            for i in 0..2 {
                let mut layer = w.spawn((
                    Sprite {
                        color: colors[i],
                        rect: Some(cells[i]),
                        ..default()
                    },
                    GunLayer,
                    Transform::from_translation(centers[i].extend(0.)),
                    if visible || i == 1 {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    },
                    ChildOf(pit),
                ));
                if i == 1 {
                    layer.insert(Colours);
                }
            }
            w.run_system_once(collapse).unwrap();
            let mut layers = w.query::<(&Cloud, &Sprite, &Transform)>();
            let mut count = 0;
            for (cloud, sprite, at) in layers.iter(w) {
                if let Cloud::Mount { .. } = cloud {
                    let i = usize::from(sprite.color == colors[1]);
                    assert_eq!(sprite.rect, Some(cells[i]));
                    assert_eq!(at.translation.truncate(), centers[i]);
                    count += 1;
                }
            }
            assert_eq!(count, if visible { 2 } else { 0 });
            if visible {
                w.resource_mut::<Time>()
                    .advance_by(Duration::from_secs_f32(0.35));
                w.run_system_once(settle).unwrap();
                let mut positions = [Vec2::ZERO; 2];
                for (cloud, sprite, at) in layers.iter(w) {
                    if let Cloud::Mount { .. } = cloud {
                        let i = usize::from(sprite.color == colors[1]);
                        positions[i] = at.translation.truncate();
                        assert_ne!(at.rotation, Quat::IDENTITY);
                        assert!(positions[i].y < centers[i].y);
                    }
                }
                let gap = centers[0].distance(centers[1]);
                assert!((positions[0].distance(positions[1]) - gap).abs() < 0.001);
                w.run_system_once(settle).unwrap();
                assert!(layers
                    .iter(w)
                    .all(|(cloud, ..)| !matches!(cloud, Cloud::Mount { .. })));
            }
        }
    }

    #[test]
    fn a_replay_freezes_speeds_and_drops_old_debris_on_a_jump() {
        let mut app = scene();
        let w = app.world_mut();
        w.non_send_mut::<SimSession>()
            .start_replay(crate::replay::Watch {
                replay: protocol::replay::Replay {
                    protocol_version: protocol::PROTOCOL_VERSION,
                    game_version: env!("CARGO_PKG_VERSION").to_owned(),
                    seed: 7,
                    tick_rate: 20,
                    setup: shared::SkirmishSetup::against_ai(1, shared::AiDifficulty::Easy),
                    orders: vec![],
                    hashes: vec![],
                    end_tick: 100,
                },
                humans: vec![],
                viewer: PlayerId(1),
                entry: protocol::history::MatchId::from_random(1),
            });
        let ruin = w
            .spawn((
                Remains {
                    elapsed: 0.,
                    grid: Vec2::ZERO,
                    tiles: 2.,
                    owner: Some(PlayerId(1)),
                    replay_jump: Some(0),
                },
                Sprite::default(),
            ))
            .id();
        let update = |w: &mut World, paused: bool, jumps: u32| {
            let mut session = w.non_send_mut::<SimSession>();
            let replay = session.watching.as_mut().unwrap();
            replay.paused = paused;
            replay.speed = 2;
            replay.jumps = jumps;
            w.resource_mut::<Time>()
                .advance_by(Duration::from_millis(125));
            w.run_system_once(settle).unwrap();
            w.get::<Remains>(ruin).map(|r| r.elapsed)
        };
        assert_eq!(update(w, false, 0), Some(0.25));
        assert_eq!(update(w, true, 0), Some(0.25));
        assert_eq!(update(w, true, 1), None);
    }

    #[test]
    fn debris_accumulates_after_the_first_impact_and_clears_gradually() {
        assert_eq!(debris_alpha(0.), 0.);
        assert_eq!(debris_alpha(0.1), 0.);
        assert!(debris_alpha(0.2) < debris_alpha(0.35));
        assert_eq!(debris_alpha(0.5), 1.);
        assert_eq!(debris_alpha(CLEAR - 1.), 0.5);
        assert_eq!(debris_alpha(CLEAR), 0.);
    }

    #[test]
    fn damage_repairs_redraw_fog_and_debris_lifetime() {
        let mut app = scene();
        let w = app.world_mut();
        let image = w.resource_mut::<Assets<Image>>().add(Image::default());
        let opaque = Cover::of(&[255; 64 * 64 * 4], UVec2::splat(64));
        w.resource::<Covers>().put(image.id(), opaque);
        let id = EntityId(24);
        let add = |w: &mut World| {
            let root = w
                .spawn((
                    Sprite {
                        image: image.clone(),
                        custom_size: Some(Vec2::splat(180.)),
                        ..default()
                    },
                    SimVisual {
                        sim_id: id,
                        kind: EntityType::Building(BuildingType::Castle),
                        revealed: true,
                        pick: Rect::default(),
                        occludes: true,
                    },
                    Anchor::CENTER,
                    ViewVisibility::VISIBLE,
                    Structure::new(4),
                ))
                .id();
            let ring = w.spawn_empty().id();
            w.resource_mut::<VisualMap>()
                .entities
                .insert(id, link(root, ring));
            root
        };
        let damage = |w: &mut World, hp: f32| {
            w.resource_mut::<VisualMap>()
                .entities
                .get_mut(&id)
                .unwrap()
                .building_view
                .as_mut()
                .unwrap()
                .health = hp;
            w.run_system_once(scorch).unwrap();
            w.query::<&Plume>().iter(w).count()
        };
        let remove = |w: &mut World, visible_death: bool| {
            let link = w.resource_mut::<VisualMap>().entities.remove(&id).unwrap();
            despawn_link(&mut w.commands(), id, link, visible_death, None);
            w.flush();
            w.run_system_once(collapse).unwrap();
        };
        let advance = |w: &mut World, dt: f32| {
            w.resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(dt));
            w.run_system_once(settle).unwrap();
            w.query::<&Remains>().iter(w).count()
        };
        let root = add(w);
        assert_eq!(damage(w, 1.), 0);
        assert_eq!(damage(w, 0.70), 1);
        assert_eq!(damage(w, 0.42), 2);
        assert_eq!(damage(w, 0.2), 4);
        assert_eq!(damage(w, 1.), 0);
        assert_eq!(w.get::<Sprite>(root).unwrap().color, Color::WHITE);
        remove(w, false);
        assert_eq!(advance(w, 0.1), 0);
        add(w);
        damage(w, 0.2);
        remove(w, true);
        assert_eq!(advance(w, 0.1), 1);
        w.insert_resource(State::new(GameState::Paused));
        assert_eq!(advance(w, CLEAR + 1.), 1);
        assert_eq!(w.query::<&Fracture>().iter(w).count(), 1);
        w.insert_resource(State::new(GameState::InGame));
        assert_eq!(advance(w, 4.5), 1);
        assert_eq!(w.query::<&Fracture>().iter(w).count(), 0);
        assert_eq!(w.query::<&Cloud>().iter(w).count(), 0);
        assert_eq!(advance(w, 4.), 0);
        // A fresh building on the same lot replaces rubble when revealed.
        add(w);
        remove(w, true);
        assert_eq!(advance(w, 0.1), 1);
        let replacement = add(w);
        w.get_mut::<SimVisual>(replacement).unwrap().revealed = false;
        assert_eq!(advance(w, 0.1), 1);
        remove(w, false);
        add(w);
        assert_eq!(advance(w, 0.1), 0);
        remove(w, false);
        add(w);
        remove(w, true);
        assert_eq!(advance(w, 0.1), 1);
        w.insert_resource(FogOfWar::new(4, default(), default()));
        assert_eq!(advance(w, 0.1), 0);
        assert_eq!(w.query::<&Cloud>().iter(w).count(), 0);
    }

    #[test]
    fn a_collapse_is_heard_once_when_the_ruin_is_in_sight_and_play_advanced() {
        let mut app = scene();
        let w = app.world_mut();
        let play = |w: &mut World, before: u64, now: u64| {
            let mut session = w.non_send_mut::<SimSession>();
            session.previous = Some(shared::WorldSnapshot::new(before));
            session.current = Some(shared::WorldSnapshot::new(now));
        };
        let fall = |w: &mut World| {
            w.spawn((
                Falling {
                    grid: Vec2::new(3., 1.),
                    owner: Some(PlayerId(2)),
                    kind: BuildingType::Barracks,
                    id: EntityId(9),
                },
                Sprite {
                    custom_size: Some(Vec2::splat(64.)),
                    ..default()
                },
                Transform::from_translation(grid_to_screen(3., 1.).extend(1.)),
                Anchor::CENTER,
                Structure::new(1),
            ));
            w.run_system_once(collapse).unwrap();
            let sounds: Vec<WorldSound> =
                w.resource_mut::<Messages<WorldSound>>().drain().collect();
            let ruins = w.query::<&Remains>().iter(w).count();
            let gone: Vec<Entity> = w
                .query_filtered::<Entity, With<Remains>>()
                .iter(w)
                .collect();
            for id in gone {
                w.despawn(id);
            }
            (sounds, ruins)
        };
        // The picture still falls when the world was replaced. It is not heard.
        play(w, 4, 4);
        let (sounds, ruins) = fall(w);
        assert!(sounds.is_empty());
        assert_eq!(ruins, 1);
        play(w, 4, 5);
        let (sounds, ruins) = fall(w);
        assert_eq!(ruins, 1);
        assert_eq!(sounds.len(), 1);
        assert!(matches!(sounds[0].cue, Cue::Collapse));
        assert!(sounds[0].position.distance(grid_to_screen(3., 1.)) < 1e-3);
        // A rival lost in the fog leaves nothing, and no report.
        w.insert_resource(FogOfWar::new(8, default(), default()));
        play(w, 5, 6);
        let (sounds, ruins) = fall(w);
        assert!(sounds.is_empty());
        assert_eq!(ruins, 0);
    }
}
