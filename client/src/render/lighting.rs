//! Prototype street lighting. Two opt-in looks, plus off.
//!
//! [`PrototypeLighting::Off`] is the game as it is: this module uploads
//! nothing, spawns nothing, and does not ask for a map picture. Dusk is a
//! steady twilight grade with warm lamps. Cycle is a separate day, driven
//! by [`PrototypeSunPhase`] (the street preview advances it; this module
//! never does). The grade reuses the scenery picture ([`super::resolution`]),
//! one fullscreen pass and one uniform. Lamps are a short list in that
//! uniform. The moving sun is a handful of tapered ground shadows sharing
//! one mesh and one material, not a shadow map.
//!
//! A lamp or a shadow belongs to a finished, revealed medieval Asian
//! barracks or stable only. Era 2 is the Middle Ages look (`techs.roe`:
//! the medieval and gunpowder ages share it). Hidden, removed, unfinished,
//! or other-culture buildings contribute nothing, so fog and construction
//! are not given away by a light.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::NonSend;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use shared::{BuildingType, Culture, EntityId, EntityType};

use super::scenery::{GradeMaterial, GRADE_LAMPS};
use crate::game_state::{GameState, PlayerCultures};
use crate::iso::grid_to_screen;
use crate::presentation::SimVisual;
use crate::session::SimSession;

/// What the street prototype is drawing. The default is the ungraded game.
#[derive(Resource, Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum PrototypeLighting {
    #[default]
    Off,
    /// Steady blue-violet twilight, lamps on, sun where the art baked it.
    Dusk,
    /// A full day. [`PrototypeSunPhase`] aims the sun and brings the lamps up
    /// at night. Independent of [`Self::Dusk`].
    Cycle,
}

/// Where the cycle sun is, as a fraction of a looping day.
///
/// `0.0` midnight, `0.25` sunrise, `0.5` noon, `0.75` sunset. The street
/// preview writes it. Values outside `[0, 1)` wrap; non-finite values read
/// as midnight.
#[derive(Resource, Default, Copy, Clone, Debug, PartialEq)]
pub struct PrototypeSunPhase(pub f32);

/// Middle Ages art. Classical is 1, industrial is 3.
const MEDIEVAL_ERA: u8 = 2;

/// Screen pixels of height for one Blender unit. `kit.py`'s camera up,
/// dotted with world up, times pixels per unit: 39.1918…, as specified.
const HEIGHT_PX: f32 = 39.19;

/// Blender tile `(x, y, z)` to world pixels. `x` is grid x, `y` is grid z,
/// `z` is up. Matches [`grid_to_screen`] on the ground and adds height
/// straight up the screen (the camera's right has no vertical component).
fn tile_to_screen(x: f32, y: f32, z: f32) -> Vec2 {
    grid_to_screen(x, y) + Vec2::new(0.0, HEIGHT_PX * z)
}

/// Lit lattice, then the stone lantern, in Blender tiles from the ground point.
const BARRACKS_LAMPS: [[f32; 3]; 2] = [[0.01, -0.092, 0.554], [-0.5, -1.04, 0.35]];

/// Registration points on the canvas alternative in medieval_yards.py.
const HEARTH: [f32; 3] = [-0.087, -0.236, 0.158];
const CAMP_LAMPS: [[f32; 3]; 2] = [HEARTH, BARRACKS_LAMPS[1]];

/// Three hanging lanterns under the eaves, then the stone lantern.
const STABLE_LAMPS: [[f32; 3]; 4] = [
    [-1.0, -0.27, 0.64],
    [0.0, -0.27, 0.64],
    [1.0, -0.27, 0.64],
    [1.2, -1.15, 0.33],
];

/// The baked sun (`kit.py`: 56° up, shadow falling to the screen's right).
/// Cycle matches that bearing when it is at the same elevation, then walks
/// away from it. Length at that elevation is about one baked shadow.
const BAKED_ELEV_DEG: f32 = 56.0;
const BAKED_SHADOW_PX: Vec2 = Vec2::new(25.004, 8.754);
/// Below this elevation (radians) the sun is too low to cast the proxy.
const SHADOW_MIN_ELEV: f32 = 0.14;
/// Caster height in world pixels. 54 / tan(56°) ≈ 36, near the baked
/// shadow of a storey (`SHADOW_PER_HEIGHT` is ~26 px per unit of height).
const SHADOW_CASTER_PX: f32 = 54.0;
const SHADOW_LENGTH_MAX: f32 = 150.0;
/// Shorter than this, the proxy is under the sprite. Don't spend a draw.
const SHADOW_DRAW_PX: f32 = 8.0;
/// Above roads (`layers::ROADS` is 0.25), under fields (0.5) and buildings.
const SHADOW_Z: f32 = 0.36;

/// A building the filter has already accepted.
#[derive(Clone)]
struct LitBuilding {
    id: u64,
    ground: Vec2,
    width: f32,
    lamps: &'static [[f32; 3]],
}

/// What has to be true before a site gets the medieval Asian lamps.
#[derive(Clone, Copy, Debug)]
struct LampSite {
    kind: BuildingType,
    culture: Culture,
    era: u8,
    finished: bool,
    revealed: bool,
    tents: bool,
}

fn wrap_phase(phase: f32) -> f32 {
    if !phase.is_finite() {
        return 0.0;
    }
    let wrapped = phase.rem_euclid(1.0);
    if wrapped == 1.0 {
        0.0
    } else {
        wrapped
    }
}

/// Sine of a simple day: -1 at midnight, 0 at sunrise and sunset, +1 at noon.
fn sun_elevation_sin(phase: f32) -> f32 {
    ((wrap_phase(phase) - 0.25) * TAU).sin()
}

/// Radians above the horizon. Negative at night. Noon is a right angle.
fn sun_elevation(phase: f32) -> f32 {
    sun_elevation_sin(phase) * FRAC_PI_2
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How strongly the lamps burn. Dusk is always on. Cycle fades them out
/// after sunrise and back in before sunset, and is fully dark at noon.
fn lamp_gain(mode: PrototypeLighting, phase: f32) -> f32 {
    match mode {
        PrototypeLighting::Off => 0.0,
        PrototypeLighting::Dusk => 1.0,
        PrototypeLighting::Cycle => 1.0 - smoothstep(-0.08, 0.32, sun_elevation_sin(phase)),
    }
}

fn mode_id(mode: PrototypeLighting) -> f32 {
    match mode {
        PrototypeLighting::Off => 0.0,
        PrototypeLighting::Dusk => 1.0,
        PrototypeLighting::Cycle => 2.0,
    }
}

/// `(mode, elevation sine, lamp gain, lamp count)` for `grade.wesl`.
fn light_uniform(mode: PrototypeLighting, phase: f32, count: u32) -> Vec4 {
    Vec4::new(
        mode_id(mode),
        sun_elevation_sin(phase),
        lamp_gain(mode, phase),
        count as f32,
    )
}

/// Screen-space angle the shadow falls toward, radians, `atan2(y, x)`.
fn shadow_bearing(phase: f32) -> f32 {
    let orbit = (wrap_phase(phase) - 0.25) * TAU;
    let baked_orbit = (BAKED_ELEV_DEG / 90.0).asin();
    BAKED_SHADOW_PX.y.atan2(BAKED_SHADOW_PX.x) + (orbit - baked_orbit)
}

fn shadow_dir(phase: f32) -> Vec2 {
    let bearing = shadow_bearing(phase);
    Vec2::new(bearing.cos(), bearing.sin())
}

/// How far the proxy reaches, in world pixels. Zero at night and at noon.
fn shadow_length_px(phase: f32) -> f32 {
    let elev = sun_elevation(phase);
    if elev <= SHADOW_MIN_ELEV {
        return 0.0;
    }
    let slope = elev.tan();
    if !slope.is_finite() {
        return 0.0;
    }
    (SHADOW_CASTER_PX / slope).min(SHADOW_LENGTH_MAX)
}

fn shadow_strength(phase: f32) -> f32 {
    let elev = sun_elevation(phase).max(0.0);
    let t = (elev / FRAC_PI_2).clamp(0.0, 1.0);
    0.50 - 0.22 * t
}

fn site_lamps(site: LampSite) -> &'static [[f32; 3]] {
    if !(site.finished && site.revealed) {
        return &[];
    }
    if site.culture != Culture::Asian || site.era != MEDIEVAL_ERA {
        return &[];
    }
    match site.kind {
        BuildingType::Barracks if site.tents => &CAMP_LAMPS,
        BuildingType::Barracks => &BARRACKS_LAMPS,
        BuildingType::Stable => &STABLE_LAMPS,
        _ => &[],
    }
}

fn shadow_width(kind: BuildingType) -> f32 {
    match kind {
        BuildingType::Stable => 96.0,
        _ => 68.0,
    }
}

/// Write lamp centers into `out` (x, y, height above the ground, 1). The
/// tail is cleared so a shorter list cannot leave yesterday's lights. Returns
/// how many were stored; extras past [`GRADE_LAMPS`] are dropped, in order.
fn pack_lamps(buildings: &[LitBuilding], out: &mut [Vec4], seconds: f32) -> u32 {
    let mut count = 0u32;
    for building in buildings {
        for lamp in building.lamps {
            let slot = count as usize;
            if slot >= out.len() {
                return count;
            }
            let center = building.ground + tile_to_screen(lamp[0], lamp[1], lamp[2]);
            // A small, asynchronous flutter only at the open fires. Sample
            // virtual time so a paused comparison freezes the same light.
            let intensity = if *lamp == HEARTH {
                let t = seconds + (building.id % 101) as f32;
                0.94 + 0.09 * (t * 8.7).sin() + 0.055 * (t * 17.3).sin()
            } else {
                1.0
            };
            out[slot] = Vec4::new(center.x, center.y, HEIGHT_PX * lamp[2], intensity);
            count += 1;
        }
    }
    for slot in &mut out[count as usize..] {
        *slot = Vec4::ZERO;
    }
    count
}

fn write_grades(grades: &mut Assets<GradeMaterial>, light: Vec4, lamps: &[Vec4; GRADE_LAMPS]) {
    let stale: Vec<_> = grades
        .iter()
        .filter(|(_, material)| material.light != light || material.lamps != *lamps)
        .map(|(id, _)| id)
        .collect();
    for id in stale {
        if let Some(mut material) = grades.get_mut(id) {
            material.light = light;
            material.lamps = *lamps;
        }
    }
}

/// A tapered quad. Local +Y is the fall direction, the origin is the base
/// (the ground anchor), and the tip is a fraction of the width. UV.y runs
/// 0 at the base to 1 at the tip; UV.x runs -1 to 1 across.
fn shadow_mesh() -> Mesh {
    let positions = vec![
        [-0.5, 0.0, 0.0],
        [0.5, 0.0, 0.0],
        [0.09, 1.0, 0.0],
        [-0.09, 1.0, 0.0],
    ];
    let uvs = vec![[-1.0, 0.0], [1.0, 0.0], [1.0, 1.0], [-1.0, 1.0]];
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0, 1.0, 1.0, 1.0]; count])
    .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]))
}

/// Shared by every sun shadow. `params.x` is the opacity; the colour and the
/// taper live in the shader so the mesh stays cached.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
struct ShadowMaterial {
    #[uniform(0)]
    params: Vec4,
}

impl Material2d for ShadowMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/shadow.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Component)]
struct SunShadow {
    id: u64,
}

#[derive(Resource, Default)]
struct SunShadowPool {
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<ShadowMaterial>>,
}

pub(super) fn register(app: &mut App) {
    app.add_plugins(Material2dPlugin::<ShadowMaterial>::default())
        .init_resource::<SunShadowPool>()
        .add_systems(OnEnter(GameState::MainMenu), clear_sun_shadows)
        .add_systems(OnEnter(GameState::PlayMenu), clear_sun_shadows)
        .add_systems(OnEnter(GameState::Multiplayer), clear_sun_shadows)
        .add_systems(OnEnter(GameState::GameSetup), clear_sun_shadows)
        .add_systems(
            Update,
            sync_prototype_lighting
                .after(crate::presentation::sync_presentation)
                .after(super::apply_render_scale)
                .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
        );
}

fn clear_sun_shadows(mut commands: Commands, shadows: Query<Entity, With<SunShadow>>) {
    for entity in &shadows {
        commands.entity(entity).despawn();
    }
}

fn qualified_buildings(
    tents: bool,
    session: &SimSession,
    cultures: &PlayerCultures,
    visuals: &Query<(&SimVisual, &Transform, &Visibility), Without<SunShadow>>,
) -> Vec<LitBuilding> {
    let Some(snapshot) = session.current.as_ref() else {
        return Vec::new();
    };
    let mut drawn: HashMap<EntityId, (Vec2, bool, EntityType)> = HashMap::new();
    for (visual, transform, visibility) in visuals {
        let EntityType::Building(kind) = visual.kind else {
            continue;
        };
        if !matches!(kind, BuildingType::Barracks | BuildingType::Stable) {
            continue;
        }
        let revealed = visual.revealed && *visibility != Visibility::Hidden;
        drawn.insert(
            visual.sim_id,
            (transform.translation.truncate(), revealed, visual.kind),
        );
    }
    let mut buildings = Vec::new();
    for entity in &snapshot.entities {
        let EntityType::Building(kind) = entity.entity_type else {
            continue;
        };
        let Some(&(ground, revealed, drawn_kind)) = drawn.get(&entity.id) else {
            continue;
        };
        if drawn_kind != entity.entity_type || !ground.is_finite() {
            continue;
        }
        let culture = cultures.of(entity.owner);
        let era = session
            .info
            .as_ref()
            .map(|info| info.era_of(entity.owner))
            .unwrap_or(1);
        let lamps = site_lamps(LampSite {
            kind,
            culture,
            era,
            finished: entity.construction.is_none(),
            revealed,
            tents,
        });
        if lamps.is_empty() {
            continue;
        }
        buildings.push(LitBuilding {
            id: entity.id.0,
            ground,
            width: shadow_width(kind),
            lamps,
        });
    }
    buildings
}

fn place_shadow(transform: &mut Transform, ground: Vec2, width: f32, phase: f32) {
    let dir = shadow_dir(phase);
    let length = shadow_length_px(phase);
    // Local +Y points along the fall, so the mesh's base stays on the anchor.
    let rotation = Quat::from_rotation_z(shadow_bearing(phase) - FRAC_PI_2);
    let translation = (ground + dir * 6.0).extend(SHADOW_Z);
    let scale = Vec3::new(width, length.max(SHADOW_DRAW_PX), 1.0);
    if transform.translation != translation {
        transform.translation = translation;
    }
    if transform.rotation != rotation {
        transform.rotation = rotation;
    }
    if transform.scale != scale {
        transform.scale = scale;
    }
}

fn sync_sun_shadows(
    commands: &mut Commands,
    phase: f32,
    cast: bool,
    buildings: &[LitBuilding],
    shadows: &mut Query<(Entity, &SunShadow, &mut Transform, &mut Visibility), Without<SimVisual>>,
    pool: &mut SunShadowPool,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<ShadowMaterial>,
) {
    if !cast {
        for (entity, ..) in shadows.iter() {
            commands.entity(entity).despawn();
        }
        return;
    }
    let mesh = if let Some(mesh) = &pool.mesh {
        mesh.clone()
    } else {
        let mesh = meshes.add(shadow_mesh());
        pool.mesh = Some(mesh.clone());
        mesh
    };
    let material = if let Some(material) = &pool.material {
        material.clone()
    } else {
        let material = materials.add(ShadowMaterial { params: Vec4::ZERO });
        pool.material = Some(material.clone());
        material
    };
    let strength = shadow_strength(phase);
    let stale = materials
        .get(&material)
        .is_some_and(|mat| mat.params.x != strength);
    if stale {
        if let Some(mut mat) = materials.get_mut(&material) {
            mat.params.x = strength;
        }
    }

    let mut seen = Vec::with_capacity(buildings.len());
    for (entity, shadow, mut transform, mut visibility) in shadows.iter_mut() {
        if let Some(building) = buildings.iter().find(|building| building.id == shadow.id) {
            seen.push(shadow.id);
            place_shadow(&mut transform, building.ground, building.width, phase);
            visibility.set_if_neq(Visibility::Inherited);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for building in buildings {
        if seen.contains(&building.id) {
            continue;
        }
        let mut transform = Transform::from_translation(building.ground.extend(SHADOW_Z));
        place_shadow(&mut transform, building.ground, building.width, phase);
        commands.spawn((
            SunShadow { id: building.id },
            Mesh2d(mesh.clone()),
            MeshMaterial2d(material.clone()),
            transform,
        ));
    }
}

/// Keep the grade uniform and the sun shadows in step with the two resources.
/// Off returns before looking at the world, once it has cleared anything a
/// previous mode left behind.
#[allow(clippy::too_many_arguments)]
fn sync_prototype_lighting(
    street: Option<Res<crate::miniatures::Street>>,
    time: Res<Time>,
    lighting: Res<PrototypeLighting>,
    phase: Res<PrototypeSunPhase>,
    session: NonSend<SimSession>,
    cultures: Res<PlayerCultures>,
    visuals: Query<(&SimVisual, &Transform, &Visibility), Without<SunShadow>>,
    mut shadows: Query<(Entity, &SunShadow, &mut Transform, &mut Visibility), Without<SimVisual>>,
    mut commands: Commands,
    mut grades: ResMut<Assets<GradeMaterial>>,
    mut materials: ResMut<Assets<ShadowMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut pool: ResMut<SunShadowPool>,
    mut settled_off: Local<bool>,
) {
    if *lighting == PrototypeLighting::Off {
        if !*settled_off {
            for (entity, ..) in &shadows {
                commands.entity(entity).despawn();
            }
            write_grades(&mut grades, Vec4::ZERO, &[Vec4::ZERO; GRADE_LAMPS]);
            *settled_off = true;
        }
        return;
    }
    *settled_off = false;

    let tents = street.is_some_and(|street| street.tents);
    let buildings = qualified_buildings(tents, &session, &cultures, &visuals);
    let gain = lamp_gain(*lighting, phase.0);
    let mut lamps = [Vec4::ZERO; GRADE_LAMPS];
    let count = if gain > 0.0 {
        pack_lamps(&buildings, &mut lamps, time.elapsed_secs())
    } else {
        0
    };
    write_grades(
        &mut grades,
        light_uniform(*lighting, phase.0, count),
        &lamps,
    );

    let cast = *lighting == PrototypeLighting::Cycle && shadow_length_px(phase.0) >= SHADOW_DRAW_PX;
    sync_sun_shadows(
        &mut commands,
        phase.0,
        cast,
        &buildings,
        &mut shadows,
        &mut pool,
        &mut meshes,
        &mut materials,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    fn asian(kind: BuildingType, era: u8, finished: bool, revealed: bool) -> LampSite {
        LampSite {
            kind,
            culture: Culture::Asian,
            era,
            finished,
            revealed,
            tents: false,
        }
    }

    #[test]
    fn phase_wraps_and_rejects_non_finite_input() {
        assert_eq!(wrap_phase(0.0), 0.0);
        assert_eq!(wrap_phase(1.0), 0.0);
        assert_eq!(wrap_phase(1.25), 0.25);
        assert!((wrap_phase(-0.25) - 0.75).abs() < 1e-5);
        assert!((wrap_phase(-1.0)).abs() < 1e-5);
        assert_eq!(wrap_phase(f32::NAN), 0.0);
        assert_eq!(wrap_phase(f32::INFINITY), 0.0);
        assert_eq!(wrap_phase(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn day_endpoints_and_a_full_turn_agree() {
        assert!((sun_elevation_sin(0.0) + 1.0).abs() < 1e-5);
        assert!(sun_elevation_sin(0.25).abs() < 1e-5);
        assert!((sun_elevation_sin(0.5) - 1.0).abs() < 1e-5);
        assert!(sun_elevation_sin(0.75).abs() < 1e-5);

        assert_eq!(lamp_gain(PrototypeLighting::Off, 0.0), 0.0);
        assert_eq!(lamp_gain(PrototypeLighting::Dusk, 0.5), 1.0);
        assert!(lamp_gain(PrototypeLighting::Cycle, 0.0) > 0.95);
        assert_eq!(lamp_gain(PrototypeLighting::Cycle, 0.5), 0.0);
        assert!(lamp_gain(PrototypeLighting::Cycle, 0.25) > 0.8);
        assert!(lamp_gain(PrototypeLighting::Cycle, 0.75) > 0.8);
        assert!(lamp_gain(PrototypeLighting::Cycle, 0.35) < 0.05);
        assert!(
            (lamp_gain(PrototypeLighting::Cycle, 0.25) - lamp_gain(PrototypeLighting::Cycle, 0.75))
                .abs()
                < 1e-5
        );

        assert_eq!(shadow_length_px(0.0), 0.0);
        assert_eq!(shadow_length_px(0.25), 0.0);
        assert_eq!(shadow_length_px(0.75), 0.0);
        assert!(shadow_length_px(0.5) < 1.0);
        assert!(shadow_length_px(0.69) > 60.0);
        assert!(shadow_length_px(0.69) <= SHADOW_LENGTH_MAX);

        for phase in [0.0, 0.25, 0.5, 0.69, 0.75] {
            assert!((shadow_length_px(phase) - shadow_length_px(phase + 1.0)).abs() < 1e-4);
            assert!((shadow_length_px(phase) - shadow_length_px(phase - 3.0)).abs() < 1e-4);
            assert!((shadow_bearing(phase) - shadow_bearing(phase + 1.0)).abs() < 1e-4);
            assert!(
                (lamp_gain(PrototypeLighting::Cycle, phase)
                    - lamp_gain(PrototypeLighting::Cycle, phase + 2.0))
                .abs()
                    < 1e-4
            );
            assert_eq!(light_uniform(PrototypeLighting::Off, phase, 4).x, 0.0);
        }
    }

    #[test]
    fn the_reference_sun_matches_the_baked_shadow_and_then_moves() {
        let baked_orbit = (BAKED_ELEV_DEG / 90.0).asin();
        let reference = 0.25 + baked_orbit / TAU;
        let baked = BAKED_SHADOW_PX.y.atan2(BAKED_SHADOW_PX.x);
        assert!((shadow_bearing(reference) - baked).abs() < 1e-3);
        // About one storey of baked shadow, not a second long stain.
        let length = shadow_length_px(reference);
        assert!((30.0..48.0).contains(&length), "{length}");
        let swung = (shadow_bearing(0.69) - shadow_bearing(reference)).abs();
        assert!(swung > 1.2, "{swung}");
        assert!(shadow_dir(reference).length() > 0.99);
    }

    #[test]
    fn blender_tiles_project_like_iso_and_rise_straight_up() {
        let step_x = tile_to_screen(1.0, 0.0, 0.0);
        assert!((step_x - Vec2::new(32.0, 16.0)).length() < 1e-4);
        let step_y = tile_to_screen(0.0, 1.0, 0.0);
        assert!((step_y - Vec2::new(-32.0, 16.0)).length() < 1e-4);
        let up = tile_to_screen(0.0, 0.0, 1.0);
        assert!((up - Vec2::new(0.0, HEIGHT_PX)).length() < 1e-4);
        assert_eq!(tile_to_screen(3.0, -2.0, 0.0), grid_to_screen(3.0, -2.0));

        let foot = tile_to_screen(-0.5, -1.04, 0.0);
        let lamp = tile_to_screen(-0.5, -1.04, 0.35);
        assert!((lamp.x - foot.x).abs() < 1e-4);
        assert!((lamp.y - foot.y - HEIGHT_PX * 0.35).abs() < 1e-3);
    }

    #[test]
    fn lamps_stay_on_finished_revealed_medieval_asian_workplaces() {
        assert_eq!(
            site_lamps(asian(BuildingType::Barracks, 2, true, true)).len(),
            2
        );
        assert_eq!(
            site_lamps(asian(BuildingType::Stable, 2, true, true)).len(),
            4
        );
        assert!(site_lamps(asian(BuildingType::Barracks, 2, false, true)).is_empty());
        assert!(site_lamps(asian(BuildingType::Stable, 2, true, false)).is_empty());
        assert!(site_lamps(asian(BuildingType::Barracks, 1, true, true)).is_empty());
        assert!(site_lamps(asian(BuildingType::Stable, 3, true, true)).is_empty());
        assert!(site_lamps(asian(BuildingType::Temple, 2, true, true)).is_empty());
        let mut european = asian(BuildingType::Barracks, 2, true, true);
        european.culture = Culture::European;
        assert!(site_lamps(european).is_empty());
        european.culture = Culture::Mediterranean;
        assert!(site_lamps(european).is_empty());
    }

    #[test]
    fn the_hearth_replaces_only_the_hall_window() {
        let mut site = asian(BuildingType::Barracks, 2, true, true);
        site.tents = true;
        assert_eq!(site_lamps(site), &[HEARTH, BARRACKS_LAMPS[1]]);
        site.kind = BuildingType::Stable;
        assert_eq!(site_lamps(site), &STABLE_LAMPS);
        site.revealed = false;
        assert!(site_lamps(site).is_empty());
    }

    #[test]
    fn packing_keeps_order_and_drops_past_the_cap() {
        let ground = Vec2::new(10.0, 20.0);
        let barracks = LitBuilding {
            id: 1,
            ground,
            width: 68.0,
            lamps: &BARRACKS_LAMPS,
        };
        let mut out = [Vec4::ZERO; 4];
        // Two barracks would be four lamps; the cap keeps the first four,
        // which is exactly one barracks of two plus the stable's first two
        // when both are offered to a four-wide buffer. Here one barracks
        // fills two and the rest stay empty.
        assert_eq!(pack_lamps(&[barracks], &mut out, 0.0), 2);
        let first = ground + tile_to_screen(0.01, -0.092, 0.554);
        assert!((out[0].x - first.x).abs() < 1e-3);
        assert!((out[0].y - first.y).abs() < 1e-3);
        assert!((out[0].z - HEIGHT_PX * 0.554).abs() < 1e-3);
        assert_eq!(out[2], Vec4::ZERO);

        let many = vec![
            LitBuilding {
                id: 2,
                ground: Vec2::ZERO,
                width: 68.0,
                lamps: &STABLE_LAMPS,
            };
            20
        ];
        let mut wide = [Vec4::splat(9.0); GRADE_LAMPS];
        assert_eq!(pack_lamps(&many, &mut wide, 0.0), GRADE_LAMPS as u32);
        assert!(wide.iter().all(|lamp| lamp.w == 1.0));
    }

    #[test]
    fn the_shadow_mesh_is_anchored_at_its_base_and_tapers() {
        let mesh = shadow_mesh();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let base: Vec<_> = positions.iter().filter(|p| p[1].abs() < 1e-5).collect();
        let tip: Vec<_> = positions
            .iter()
            .filter(|p| (p[1] - 1.0).abs() < 1e-5)
            .collect();
        assert_eq!((base.len(), tip.len()), (2, 2));
        let base_width = (base[0][0] - base[1][0]).abs();
        let tip_width = (tip[0][0] - tip[1][0]).abs();
        assert!(base_width > tip_width * 4.0);
        assert!(positions.iter().any(|p| p[0] < 0.0 && p[1].abs() < 1e-5));
        assert!(positions.iter().any(|p| p[0] > 0.0 && p[1].abs() < 1e-5));
    }

    #[test]
    fn the_grade_shader_holds_the_same_lamp_cap() {
        let src = include_str!("../../assets/shaders/grade.wesl");
        let array = format!("array<vec4<f32>, {GRADE_LAMPS}>");
        let bound = format!("i < {GRADE_LAMPS}u");
        assert!(src.contains(&array), "{array}");
        assert!(src.contains(&bound), "{bound}");
        assert!(src.contains("light.x > 0.5"));
        let shadow = include_str!("../../assets/shaders/shadow.wesl");
        assert!(shadow.contains("smoothstep"));
    }
}
