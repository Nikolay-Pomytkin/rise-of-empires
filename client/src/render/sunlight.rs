//! Opt-in study of light on a sprite world. There is no list of lights in
//! the fullscreen shader. Each participating building shares two materials
//! with every other instance of the same artwork. Depth and fog follow its
//! existing root, so the glow vanishes when its sprite does.
mod readers;

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use bevy::sprite_render::{Material2dKey, Material2dPipeline};
use shared::{EntityType, ResourceType, UnitType};

use super::{GradeMaterial, LandMaterial, RoadMaterial, WaterMaterial};
use crate::presentation::{CitizenVisual, SimVisual};

pub struct SunlightPlugin;
impl Plugin for SunlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(Material2dPlugin::<Relief>::default())
            .init_resource::<StudySun>()
            .init_resource::<LotAtlas>()
            .add_systems(Update, set_hour)
            .add_systems(PostUpdate, readers::study)
            .add_systems(
                PostUpdate,
                (attach, unit_contacts, illuminate, show_lots).chain(),
            );
    }
}

#[derive(Resource)]
pub struct StudySun {
    pub enabled: bool,
    pub hour: f32,
    pub lamps: bool,
    cycle: bool,
}

impl Default for StudySun {
    fn default() -> Self {
        let h = std::env::var("ROE_HOUR")
            .ok()
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|x| x.is_finite());
        Self {
            enabled: h.is_some(),
            hour: h.unwrap_or(15.5).rem_euclid(24.),
            lamps: std::env::var_os("ROE_NO_LAMPS").is_none(),
            cycle: false,
        }
    }
}

fn set_hour(keys: Res<ButtonInput<KeyCode>>, time: Res<Time>, mut sun: ResMut<StudySun>) {
    if keys.just_pressed(KeyCode::F6) {
        sun.enabled = !sun.enabled;
    }
    if keys.just_pressed(KeyCode::F7) {
        sun.enabled = true;
        sun.cycle = false;
        sun.hour = (sun.hour + 1.).rem_euclid(24.);
    }
    if keys.just_pressed(KeyCode::F8) {
        sun.enabled = true;
        sun.cycle = !sun.cycle;
    }
    if keys.just_pressed(KeyCode::F9) {
        sun.lamps = !sun.lamps;
    }
    if sun.enabled && sun.cycle {
        sun.hour = (sun.hour + time.delta_secs() * 0.4).rem_euclid(24.);
    }
}

// The display target has an alpha channel. Preserve the contribution of
// actual light sources there so the final exposure leaves them luminous
// while darkening orange roof tiles and autumn trees normally. Intervening
// opaque sprites replace alpha as usual, occluding the light behind them.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct SurfacePass(bool);

impl From<&Relief> for SurfacePass {
    fn from(m: &Relief) -> Self {
        Self(m.light.w > 0.5)
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(SurfacePass)]
struct Relief {
    #[uniform(0)]
    light: Vec4,
    #[texture(1)]
    #[sampler(2)]
    maps: Handle<Image>,
}
impl Material2d for Relief {
    fn fragment_shader() -> ShaderRef {
        "shaders/sunlight.wesl".into()
    }

    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            if let Some(target) = desc
                .fragment
                .as_mut()
                .and_then(|f| f.targets.first_mut())
                .and_then(Option::as_mut)
            {
                target.blend = Some(BlendState {
                    color: BlendState::ALPHA_BLENDING.color,
                    alpha: BlendComponent {
                        src_factor: BlendFactor::Zero,
                        dst_factor: BlendFactor::OneMinusSrcAlpha,
                        operation: BlendOperation::Add,
                    },
                });
            }
        }
        Ok(())
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Resource, Default)]
struct LotAtlas {
    quad: Option<Handle<Mesh>>,
    incense: Option<Handle<Relief>>,
    contacts: HashMap<Contact, (Handle<Mesh>, Handle<Relief>)>,
    lots: HashMap<String, [Handle<Relief>; 2]>,
}

// Registration is measured by the baker. Every subject has the same
// screen-to-world density but a different tight frame around its shadow.
fn frames() -> &'static HashMap<String, [f32; 4]> {
    static FRAMES: std::sync::OnceLock<HashMap<String, [f32; 4]>> = std::sync::OnceLock::new();
    FRAMES.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/sunlight/frames.json"))
            .expect("sunlight map bounds")
    })
}

fn lot(sprite: &Sprite) -> Option<(&str, [f32; 4])> {
    let stem = sprite.image.path()?.path().file_stem()?.to_str()?;
    let key = stem.strip_suffix("_base").unwrap_or(stem);
    frames().get(key).map(|rect| (key, *rect))
}

#[derive(Component, Clone, Copy, Debug, Hash, Eq, PartialEq)]
enum Contact {
    Foot,
    Hull,
    Ship,
}

fn contact(kind: UnitType, afloat: bool) -> Option<Contact> {
    if afloat {
        Some(match kind {
            UnitType::HeavyWarship | UnitType::Warship => Contact::Ship,
            _ => Contact::Hull,
        })
    } else if matches!(
        kind,
        UnitType::Citizen
            | UnitType::Infantry
            | UnitType::Scout
            | UnitType::Archer
            | UnitType::Merchant
    ) {
        Some(Contact::Foot)
    } else {
        None
    }
}

#[derive(Component)]
struct ContactMark(Contact, Entity);

// Swap the child only on a transition. A passenger remains the same
// simulation entity and animation root from road to boat and back.
fn unit_contacts(
    mut commands: Commands,
    sun: Res<StudySun>,
    mut atlas: ResMut<LotAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Relief>>,
    units: Query<(
        Entity,
        &SimVisual,
        &CitizenVisual,
        &Transform,
        Option<&ContactMark>,
    )>,
    mut surfaces: Query<&mut Transform, Without<SimVisual>>,
) {
    if !sun.enabled {
        return;
    }
    for (root, visual, motion, parent, previous) in &units {
        let EntityType::Unit(kind) = visual.kind else {
            continue;
        };
        if !visual.revealed {
            continue;
        }
        let next = contact(kind, motion.afloat());
        // Between water and sand in terrain::layer_z. The beach clips
        // the far arc of the ripple, including while a passenger disembarks.
        let z = if motion.afloat() {
            super::layers::GROUND - 0.015 - parent.translation.z
        } else {
            -0.0002
        };
        if next == previous.map(|p| p.0) {
            if let Some(old) = previous {
                if let Ok(mut surface) = surfaces.get_mut(old.1) {
                    if surface.translation.z != z {
                        surface.translation.z = z;
                    }
                }
            }
            continue;
        }
        if let Some(old) = previous {
            commands.entity(old.1).despawn();
            commands.entity(root).remove::<ContactMark>();
        }
        let Some(mark) = next else { continue };
        let (quad, material) = atlas.contacts.entry(mark).or_insert_with(|| {
            let (width, height, mode) = match mark {
                Contact::Foot => (84., 40., -2.),
                Contact::Hull => (84., 42., -3.),
                Contact::Ship => (154., 77., -3.),
            };
            (
                meshes.add(Rectangle::new(width, height)),
                materials.add(Relief {
                    light: Vec4::new(0., 0., 0., mode),
                    maps: Handle::default(),
                }),
            )
        });
        let child = commands
            .spawn((
                ChildOf(root),
                Mesh2d(quad.clone()),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0., 0., z),
            ))
            .id();
        commands.entity(root).insert(ContactMark(mark, child));
    }
}

#[derive(Component)]
struct LitLot;

#[allow(clippy::too_many_arguments)]
fn attach(
    mut commands: Commands,
    sun: Res<StudySun>,
    server: Res<AssetServer>,
    mut atlas: ResMut<LotAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Relief>>,
    lots: Query<
        (Entity, &SimVisual, &Sprite, &Transform),
        (Without<LitLot>, Without<CitizenVisual>),
    >,
) {
    if !sun.enabled {
        return;
    }
    for (root, visual, sprite, transform) in &lots {
        if !visual.revealed || sprite.color.alpha() < 0.999 {
            continue;
        }
        if !matches!(
            visual.kind,
            EntityType::Building(_) | EntityType::ResourceNode(ResourceType::Wood)
        ) {
            continue;
        }
        let Some((key, [x, y, w, h])) = lot(sprite) else {
            continue;
        };
        let tree = key.starts_with("tree_");
        let quad = atlas
            .quad
            .get_or_insert_with(|| meshes.add(Rectangle::new(1., 1.)))
            .clone();
        let incense = (key == "temple_asian").then(|| {
            atlas
                .incense
                .get_or_insert_with(|| {
                    materials.add(Relief {
                        maps: Handle::default(),
                        light: Vec4::new(0., 0., 0., -4.),
                    })
                })
                .clone()
        });
        let pair = atlas.lots.entry(key.to_owned()).or_insert_with(|| {
            let maps = server
                .load_builder()
                .with_settings(|settings: &mut ImageLoaderSettings| {
                    settings.is_srgb = false;
                    settings.sampler = bevy::image::ImageSampler::linear();
                    settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
                })
                .load(format!("sunlight/{key}.png"));
            [if tree { -1. } else { 0. }, 1.].map(|surface| {
                materials.add(Relief {
                    maps: maps.clone(),
                    light: Vec4::new(0., 0., 0., surface),
                })
            })
        });
        commands
            .entity(root)
            .insert(LitLot)
            .with_children(|children| {
                if let Some(handle) = incense {
                    // Project the tips of the sticks in medieval_asian.temple.
                    let altar = crate::iso::grid_to_screen(-0.95, -1.02);
                    let base = altar + Vec2::Y * (0.47 * 39.192);
                    children.spawn((
                        Mesh2d(quad.clone()),
                        MeshMaterial2d(handle),
                        Transform::from_translation((base + Vec2::new(12., 32.)).extend(0.000024))
                            .with_scale(Vec3::new(64., 64., 1.)),
                    ));
                }
                // Under the selection ring for ground, over the team stripe for
                // the facade. One grid step changes depth by 0.003.
                for (handle, z) in pair
                    .iter()
                    .zip([0.7 - transform.translation.z, 0.000016])
                    .take(if tree { 1 } else { 2 })
                {
                    children.spawn((
                        Mesh2d(quad.clone()),
                        MeshMaterial2d(handle.clone()),
                        Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, h, 1.)),
                    ));
                }
            });
    }
}

// Update existing uniforms only on a clock change, including materials
// created late when a new terrain chunk or district comes into view.
fn illuminate(
    sun: Res<StudySun>,
    mut land: ResMut<Assets<LandMaterial>>,
    mut water: ResMut<Assets<WaterMaterial>>,
    mut roads: ResMut<Assets<RoadMaterial>>,
    mut grades: ResMut<Assets<GradeMaterial>>,
    mut relief: ResMut<Assets<Relief>>,
    mut was_on: Local<bool>,
) {
    if !sun.enabled && !*was_on {
        return;
    }
    *was_on = sun.enabled;
    let on = f32::from(sun.enabled);
    let hour = if sun.enabled { sun.hour } else { 0. };
    let lamps = f32::from(sun.lamps);
    macro_rules! update {
        ($assets:ident, $field:ident, $m:ident, $value:expr) => {{
            let changes: Vec<_> = $assets
                .iter()
                .filter_map(|(id, $m)| {
                    let next = $value;
                    ($m.$field != next).then_some((id, next))
                })
                .collect();
            for (id, next) in changes {
                if let Some(mut m) = $assets.get_mut(id) {
                    m.$field = next;
                }
            }
        }};
    }
    update!(land, look, m, Vec4::new(m.look.x, m.look.y, on, m.look.w));
    update!(
        water,
        params,
        m,
        Vec4::new(m.params.x, m.params.y, m.params.z, on)
    );
    update!(roads, edge, m, Vec4::new(m.edge.x, m.edge.y, on, m.edge.w));
    update!(grades, params, m, Vec4::new(m.params.x, hour, on, 0.));
    update!(relief, light, m, Vec4::new(hour, on, lamps, m.light.w));
}

fn show_lots(
    sun: Res<StudySun>,
    mut drawn: Local<bool>,
    mut layers: Query<&mut Visibility, With<MeshMaterial2d<Relief>>>,
) {
    if *drawn != sun.enabled {
        for mut visibility in &mut layers {
            *visibility = if sun.enabled {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
        }
        *drawn = sun.enabled;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn a_passenger_gains_and_loses_a_waterline_without_changing_unit_type() {
        use UnitType::*;
        for (kind, ashore) in [(Infantry, Some(Contact::Foot)), (Cavalry, None)] {
            let marks = [false, true, false].map(|afloat| contact(kind, afloat));
            assert_eq!(marks, [ashore, Some(Contact::Hull), ashore]);
        }
        assert_eq!(contact(FishingBoat, true), Some(Contact::Hull));
        assert_eq!(contact(HeavyWarship, true), Some(Contact::Ship));
    }

    #[test]
    fn linear_maps_match_the_bakers_registered_ground_frames() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sunlight");
        assert!(frames().contains_key("town_center_large_asian"));
        assert!(frames().contains_key("university_asian"));
        assert!(frames().contains_key("tree_0"));
        for (name, &[x, y, w, h]) in frames() {
            assert!(x.is_finite() && y.is_finite() && w > 0. && h > 0.);
            let mut header = [0; 26];
            std::fs::File::open(dir.join(format!("{name}.png")))
                .unwrap()
                .read_exact(&mut header)
                .unwrap();
            assert_eq!(&header[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(&header[24..26], &[8, 6], "{name} must be RGBA8");
            let width = u32::from_be_bytes(header[16..20].try_into().unwrap());
            let height = u32::from_be_bytes(header[20..24].try_into().unwrap());
            let (density, rows) = if name.starts_with("tree_") {
                (0.375, 1.)
            } else {
                (0.75, 3.)
            };
            assert_eq!(width, 2 * (w * density).round() as u32, "{name}");
            assert_eq!(height, (h * density * rows).round() as u32, "{name}");
        }
    }
}
