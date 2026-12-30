//! Daylight and lamps on a sprite world. There is no list of lights in
//! the fullscreen shader. Instances of each artwork share materials for
//! ground, surfaces and, at docks, reflections. Depth and fog follow the
//! existing root, so the glow vanishes when its sprite does.
mod clock;
mod readers;
mod wake;

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, BlendComponent, BlendFactor, BlendOperation, BlendState, RenderPipelineDescriptor,
    SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use bevy::sprite_render::{Material2dKey, Material2dPipeline};
use shared::{EntityType, UnitType};

use clock::set_hour;
pub use clock::Sunlight;

use super::sheets::{Dress, FootShadow};
use super::{GradeMaterial, LandMaterial, RoadMaterial};
use crate::overlays::{Silhouette, TeamLayer};
use crate::presentation::{CitizenVisual, Scaffold, SelectionRing, SimVisual};

pub struct SunlightPlugin;
impl Plugin for SunlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<Relief>::default(),
            SpriteMaterialPlugin::<PreserveColor>::default(),
        ))
        .init_resource::<Sunlight>()
        .init_resource::<LotAtlas>()
        .add_systems(
            Update,
            set_hour
                .after(crate::session::drive_sim)
                .before(super::apply_render_scale),
        )
        .add_systems(
            Update,
            protect_colors
                .after(set_hour)
                .after(crate::overlays::update_silhouettes),
        )
        .add_systems(PostUpdate, readers::study)
        .add_systems(
            PostUpdate,
            (
                detach_changed,
                attach,
                unit_contacts,
                illuminate,
                show_lots,
                // The broad wake quad can still intersect the view when the
                // hull leaves it. Read this frame's visibility after culling.
                wake::update.after(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
            )
                .chain(),
        );
    }
}

// Keep normal RGB blending. In map alpha, 1 is ordinary scenery and 0
// means a fully visible lamp or player marking. Each subsequent ordinary
// sprite (including fog) covers the signal by its own opacity.
pub(super) fn preserve_color(desc: &mut RenderPipelineDescriptor) {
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

// Extend the original Bevy sprite in place. It still uses its own atlas,
// team tint, slicing, visibility and depth, with no additional draw.
#[derive(Asset, Reflect, AsBindGroup, Clone)]
pub(super) struct PreserveColor {}

impl MaterialExtension2d for PreserveColor {
    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        preserve_color(desc);
        Ok(())
    }
}

type Marking = Or<(
    With<TeamLayer>,
    With<Silhouette>,
    With<SelectionRing>,
    With<super::activity::Colours>,
)>;

pub(super) fn protect_colors(
    mut commands: Commands,
    sun: Res<Sunlight>,
    mut materials: ResMut<Assets<PreserveColor>>,
    mut handle: Local<Option<Handle<PreserveColor>>>,
    markings: Query<
        (Entity, Has<SpriteMaterial<PreserveColor>>),
        (
            Marking,
            Without<SpriteMaterial<super::wind::Breeze>>,
            Without<SpriteMaterial<super::harvest::Harvest>>,
            // These see to it themselves (`SheetMaterial`).
            Without<SpriteMaterial<super::sheets::Dressed>>,
        ),
    >,
) {
    if !sun.enabled && handle.is_none() {
        return;
    }
    if !sun.enabled {
        for (entity, protected) in &markings {
            if protected {
                commands
                    .entity(entity)
                    .remove::<SpriteMaterial<PreserveColor>>();
            }
        }
        *handle = None;
        return;
    }
    let handle = handle.get_or_insert_with(|| materials.add(PreserveColor {}));
    for (entity, protected) in &markings {
        if !protected {
            commands
                .entity(entity)
                .insert(SpriteMaterial(handle.clone()));
        }
    }
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
struct SurfacePass(bool);

impl From<&Relief> for SurfacePass {
    fn from(m: &Relief) -> Self {
        Self(m.light.w == SURFACE || m.light.w == QUAY_SURFACE || m.light.w == REFLECTION)
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(SurfacePass)]
struct Relief {
    electric: bool,
    #[uniform(0)]
    light: Vec4,
    // Share the existing uniform block. Only the two boat materials and
    // quay reflections use the match clock, so other lots stay unchanged.
    #[uniform(0)]
    water_phase: f32,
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
            preserve_color(desc);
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
    // Only live instances own strong handles. Let the previous age's maps
    // leave GPU memory when the last matching structure is removed.
    lots: HashMap<String, Vec<AssetId<Relief>>>,
}

// Modes of sunlight.wesl. A quay has a fourth texture row
// for reflection rays. It is drawn between water and sand, under the boats.
const HULL: f32 = -3.;
const SHIP: f32 = -3.25;
const SURFACE: f32 = 1.;
const QUAY_GROUND: f32 = 2.;
const QUAY_SURFACE: f32 = 3.;
const REFLECTION: f32 = 4.;

fn passes(key: &str) -> &'static [f32] {
    if key.starts_with("tree_") {
        &[-1.]
    } else if key.starts_with("dockyard_") {
        &[QUAY_GROUND, QUAY_SURFACE, REFLECTION]
    } else {
        &[0., SURFACE]
    }
}

// The baker measures a tight world-space frame around each moving shadow.
pub(super) fn frames() -> &'static HashMap<String, [f32; 4]> {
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

fn map_path(key: &str) -> String {
    format!("sunlight/{key}.png")
}

/// The file of the light on the sprite at a manifest `path`, if it has one.
#[cfg(any(target_arch = "wasm32", test))]
pub fn map_file(path: &str) -> Option<String> {
    let stem = path.rsplit('/').next()?.strip_suffix(".png")?;
    let key = stem.strip_suffix("_{layer}").unwrap_or(stem);
    frames().contains_key(key).then(|| map_path(key))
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
    sun: Res<Sunlight>,
    dress: Res<Dress>,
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
            super::terrain::WAKE_Z - parent.translation.z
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
        let at = Transform::from_xyz(0., 0., z);
        let (width, height, mode) = match mark {
            Contact::Foot => {
                let shadow = (ChildOf(root), FootShadow::bundle(&dress), at);
                let child = commands.spawn(shadow).id();
                commands.entity(root).insert(ContactMark(mark, child));
                continue;
            }
            // Keep the plane's 2:1 projection. A little space aft of the
            // original baked curl lets a second, softer crest disperse.
            Contact::Hull => (160., 80., HULL),
            Contact::Ship => (282., 141., SHIP),
        };
        let (quad, material) = atlas.contacts.entry(mark).or_insert_with(|| {
            (
                meshes.add(Rectangle::new(width, height)),
                materials.add(Relief {
                    electric: false,
                    light: Vec4::new(0., 0., 0., mode),
                    water_phase: 0.,
                    maps: Handle::default(),
                }),
            )
        });
        let child = commands
            .spawn((
                ChildOf(root),
                Mesh2d(quad.clone()),
                MeshMaterial2d(material.clone()),
                at,
                wake::Wake::default(),
                MeshTag::new(0),
            ))
            .id();
        commands.entity(root).insert(ContactMark(mark, child));
    }
}

#[derive(Component)]
struct LitLot(AssetId<Image>);

#[derive(Component)]
struct LotLayer;

// Send transparency (rather than opacity) so ordinary lots with the
// default tag of zero still get full daylight. Each stage keeps sharing
// its materials with other sites, even if they have different progress.
fn site_fade(sprite: &Sprite) -> u32 {
    ((1. - sprite.color.alpha()) * 255.).round() as u32
}

// Crops swap artwork in place. Wall ribbons replace opaque posts and
// scaffolds disappear when construction ends. Keep all other children.
fn detach_changed(
    mut commands: Commands,
    lots: Query<
        (
            Entity,
            &LitLot,
            &Sprite,
            &Visibility,
            &Children,
            Has<Scaffold>,
        ),
        Or<(Changed<Sprite>, Changed<Visibility>)>,
    >,
    mut layers: Query<Option<&mut MeshTag>, With<LotLayer>>,
) {
    for (root, lot, sprite, visibility, children, site) in &lots {
        if sprite.image.id() == lot.0
            && (site || sprite.color.alpha() >= 0.999)
            && *visibility != Visibility::Hidden
        {
            if site {
                let fade = site_fade(sprite);
                for child in children.iter() {
                    if let Ok(Some(mut tag)) = layers.get_mut(child) {
                        if tag.value != fade {
                            tag.value = fade;
                        }
                    }
                }
            }
            continue;
        }
        for child in children.iter() {
            if layers.contains(child) {
                commands.entity(child).despawn();
            }
        }
        commands.entity(root).remove::<LitLot>();
    }
}

// Local Z is relative to the sprite. Fields sit below the normal
// shadow plane, including on the first frame of a new crop stage.
fn ground_z(depth: f32) -> f32 {
    (0.7 - depth).min(-0.001)
}

#[allow(clippy::too_many_arguments)]
fn attach(
    mut commands: Commands,
    sun: Res<Sunlight>,
    server: Res<AssetServer>,
    mut atlas: ResMut<LotAtlas>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Relief>>,
    lots: Query<
        (Entity, Option<&SimVisual>, &Sprite, &Transform, &Visibility),
        (
            Without<LitLot>,
            Without<CitizenVisual>,
            Or<(With<SimVisual>, With<Scaffold>)>,
        ),
    >,
) {
    if !sun.enabled {
        return;
    }
    for (root, visual, sprite, transform, visibility) in &lots {
        if *visibility == Visibility::Hidden
            || visual.is_some_and(|v| !v.revealed)
            || (visual.is_some() && sprite.color.alpha() < 0.999)
        {
            continue;
        }
        let Some((key, [x, y, w, h])) = lot(sprite) else {
            continue;
        };
        let quad = atlas
            .quad
            .get_or_insert_with(|| meshes.add(Rectangle::new(1., 1.)))
            .clone();
        let incense = (key == "temple_asian").then(|| {
            atlas
                .incense
                .get_or_insert_with(|| {
                    materials.add(Relief {
                        electric: false,
                        maps: Handle::default(),
                        light: Vec4::new(0., 0., 0., -4.),
                        water_phase: 0.,
                    })
                })
                .clone()
        });
        let cached = atlas.lots.get(key).and_then(|ids| {
            ids.iter()
                .map(|&id| materials.get_strong_handle(id))
                .collect::<Option<Vec<_>>>()
        });
        let layers = cached.unwrap_or_else(|| {
            let maps = server
                .load_builder()
                .with_settings(|settings: &mut ImageLoaderSettings| {
                    settings.is_srgb = false;
                    settings.sampler = bevy::image::ImageSampler::linear();
                    settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
                })
                .load(map_path(key));
            let electric = key.ends_with("_modern")
                || matches!(key, "cosmodrome" | "hadron_collider" | "hoover_dam");
            let layers: Vec<_> = passes(key)
                .iter()
                .map(|&mode| {
                    materials.add(Relief {
                        electric,
                        maps: maps.clone(),
                        light: Vec4::new(0., 0., 0., mode),
                        water_phase: 0.,
                    })
                })
                .collect();
            atlas
                .lots
                .insert(key.to_owned(), layers.iter().map(Handle::id).collect());
            layers
        });
        commands
            .entity(root)
            .insert(LitLot(sprite.image.id()))
            .with_children(|children| {
                if let Some(handle) = incense {
                    // Project the tips of the sticks in medieval_asian.temple.
                    let altar = crate::iso::grid_to_screen(-0.95, -1.02);
                    let base = altar + Vec2::Y * (0.47 * 39.192);
                    children.spawn((
                        LotLayer,
                        Mesh2d(quad.clone()),
                        MeshMaterial2d(handle),
                        Transform::from_translation((base + Vec2::new(12., 32.)).extend(0.000024))
                            .with_scale(Vec3::new(64., 64., 1.)),
                    ));
                }
                // Under the selection ring for ground, over the team stripe for
                // the facade. One grid step changes depth by 0.003.
                let depth = transform.translation.z;
                for (handle, z) in layers.iter().zip([
                    ground_z(depth),
                    0.000016,
                    super::terrain::REFLECTION_Z - depth,
                ]) {
                    let mut layer = children.spawn((
                        LotLayer,
                        Mesh2d(quad.clone()),
                        MeshMaterial2d(handle.clone()),
                        Transform::from_xyz(x, y, z).with_scale(Vec3::new(w, h, 1.)),
                    ));
                    if visual.is_none() {
                        layer.insert(MeshTag::new(site_fade(sprite)));
                    }
                }
            });
    }
}

/// The hour the materials are lit for. The sun moves a hundredth of an hour
/// at a time, too little to see. Every material on the map would be made
/// anew for each tick otherwise: at noon it takes ten of them to get that far.
fn step(hour: f32) -> f32 {
    (hour * 100.).round() / 100.
}

impl Sunlight {
    /// The hour everything is lit for, and whether it is lit at all.
    pub(super) fn drawn(&self) -> (f32, bool) {
        let hour = if self.enabled { step(self.hour) } else { 0. };
        (hour, self.enabled)
    }
}

// Update existing uniforms only on a clock change, including materials
// created late when a new terrain chunk or district comes into view.
fn illuminate(
    session: NonSend<crate::session::SimSession>,
    sun: Res<Sunlight>,
    mut land: ResMut<Assets<LandMaterial>>,
    mut roads: ResMut<Assets<RoadMaterial>>,
    mut grades: ResMut<Assets<GradeMaterial>>,
    mut relief: ResMut<Assets<Relief>>,
    mut was_on: Local<bool>,
) {
    if !sun.enabled && !*was_on {
        return;
    }
    *was_on = sun.enabled;
    let (hour, on) = sun.drawn();
    let on = f32::from(on);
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
    update!(roads, edge, m, Vec4::new(m.edge.x, m.edge.y, on, m.edge.w));
    update!(grades, params, m, Vec4::new(m.params.x, hour, on, 0.));
    // WESL uses integer harmonics of one turn every 256 seconds. As with
    // the surf, pausing or seeking leaves the same pattern at a given tick.
    let phase = super::water::water_time(session.tick(), session.tick_rate)
        * (std::f32::consts::TAU / 256.);
    update!(
        relief,
        water_phase,
        m,
        if matches!(m.light.w, HULL | SHIP | REFLECTION) {
            phase
        } else {
            0.
        }
    );
    // Light kind for the shader: 0 off, 1 flame, 2 electric.
    update!(
        relief,
        light,
        m,
        Vec4::new(
            hour,
            on,
            lamps * if m.electric { 2. } else { 1. },
            m.light.w
        )
    );
}

fn show_lots(
    sun: Res<Sunlight>,
    mut drawn: Local<bool>,
    mut layers: Query<&mut Visibility, Or<(With<MeshMaterial2d<Relief>>, With<FootShadow>)>>,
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
    fn soil_stays_below_fields_and_ordinary_buildings() {
        for depth in [0.5, 0.7, 1.0, 10.0] {
            let z = depth + ground_z(depth);
            assert!(z < depth && z <= 0.700001);
        }
    }

    #[test]
    fn a_day_takes_a_tenth_of_the_updates_and_is_never_far_from_the_sun() {
        const TICKS: u32 = 7 * 60 * 20;
        let sun = |tick: u32| 7.5 + 9.0 * tick as f32 / TICKS as f32;
        let lit: Vec<f32> = (0..TICKS).map(|tick| step(sun(tick))).collect();
        for (tick, &hour) in lit.iter().enumerate() {
            let off = (hour - sun(tick as u32)).abs();
            assert!(off < 0.0051, "at {tick}: {hour}");
        }
        let updates = lit.windows(2).filter(|pair| pair[0] != pair[1]).count();
        assert_eq!(updates, 900);
    }

    #[test]
    fn only_markings_get_protection_and_the_switch_restores_the_sprite() {
        let mut app = App::new();
        app.insert_resource(Sunlight {
            enabled: false,
            hour: 21.,
            lamps: true,
        })
        .init_resource::<Assets<PreserveColor>>()
        .add_systems(Update, protect_colors);
        let body = app.world_mut().spawn(Sprite::default()).id();
        let mask = app
            .world_mut()
            .spawn((
                TeamLayer { tint: Color::WHITE },
                Sprite::default(),
                ChildOf(body),
                Visibility::Hidden,
            ))
            .id();
        let selected = app
            .world_mut()
            .spawn((SelectionRing, Sprite::default()))
            .id();
        let protected = |app: &App, e| {
            app.world()
                .get::<SpriteMaterial<PreserveColor>>(e)
                .is_some()
        };
        app.update();
        assert!(!protected(&app, mask));
        app.world_mut().resource_mut::<Sunlight>().enabled = true;
        app.update();
        assert!(protected(&app, mask) && protected(&app, selected));
        assert!(!protected(&app, body));
        assert_eq!(
            *app.world().get::<Visibility>(mask).unwrap(),
            Visibility::Hidden
        );
        let new_owner = app
            .world_mut()
            .spawn((TeamLayer { tint: Color::BLACK }, Sprite::default()))
            .id();
        app.update();
        assert!(protected(&app, new_owner));
        app.world_mut().resource_mut::<Sunlight>().enabled = false;
        app.update();
        for e in [mask, selected, new_owner] {
            assert!(!protected(&app, e));
            assert!(app.world().get::<Sprite>(e).is_some());
        }
    }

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
    fn overlapping_scaffolds_keep_their_shadows_through_the_fade() {
        let mut app = App::new();
        app.add_systems(Update, detach_changed);
        let sprite = Sprite::default();
        let id = sprite.image.id();
        let root = app.world_mut().spawn((sprite, Scaffold, LitLot(id))).id();
        let light = app
            .world_mut()
            .spawn((LotLayer, MeshTag::new(0), ChildOf(root)))
            .id();
        for (alpha, expected) in [(1., 0), (0.5, 128), (0.2, 204), (1., 0)] {
            app.world_mut()
                .get_mut::<Sprite>(root)
                .unwrap()
                .color
                .set_alpha(alpha);
            app.update();
            assert_eq!(app.world().get::<MeshTag>(light).unwrap().value, expected);
        }
        *app.world_mut().get_mut::<Visibility>(root).unwrap() = Visibility::Hidden;
        app.update();
        assert!(app.world().get_entity(light).is_err());
    }

    #[test]
    fn a_crop_swap_a_faded_post_or_hidden_scaffold_drops_only_its_light() {
        let mut app = App::new();
        app.add_systems(Update, detach_changed);
        for case in 0..3 {
            let sprite = Sprite::default();
            let id = sprite.image.id();
            let root = app.world_mut().spawn((sprite, LitLot(id))).id();
            let light = app.world_mut().spawn((LotLayer, ChildOf(root))).id();
            let mask = app.world_mut().spawn(ChildOf(root)).id();
            app.update();
            assert!(app.world().get::<LotLayer>(light).is_some());
            let world = app.world_mut();
            match case {
                0 => {
                    world.get_mut::<Sprite>(root).unwrap().image =
                        Assets::<Image>::default().reserve_handle()
                }
                1 => world.get_mut::<Sprite>(root).unwrap().color = Color::NONE,
                _ => *world.get_mut::<Visibility>(root).unwrap() = Visibility::Hidden,
            };
            app.update();
            assert!(app.world().get::<LitLot>(root).is_none());
            assert!(app.world().get_entity(light).is_err());
            assert_eq!(app.world().get::<ChildOf>(mask).unwrap().parent(), root);
        }
    }

    #[test]
    fn linear_maps_match_the_bakers_registered_ground_frames() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sunlight");
        assert!(frames().contains_key("town_center_large_asian"));
        assert!(frames().contains_key("university_asian"));
        assert!(frames().contains_key("tree_0"));
        for side in ["px", "pz", "nx", "nz"] {
            let key = format!("dockyard_{side}_mediterranean");
            assert!(frames().contains_key(&key));
            assert_eq!(passes(&key), [QUAY_GROUND, QUAY_SURFACE, REFLECTION]);
        }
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
            } else if name.starts_with("dockyard_") {
                (0.75, 4.)
            } else if ["mountain_", "farm", "scaffold_"]
                .iter()
                .any(|prefix| name.starts_with(prefix))
                || shared::BuildingType::WONDERS
                    .iter()
                    .any(|&b| super::super::building_art(b) == name)
            {
                (0.5, 3.)
            } else {
                (0.75, 3.)
            };
            assert_eq!(width, 2 * (w * density).round() as u32, "{name}");
            assert!(
                width.max(height) <= 2048,
                "{name} exceeds the texture budget"
            );
            assert_eq!(height, (h * density * rows).round() as u32, "{name}");
        }
    }
}
