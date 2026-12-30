//! The sea and the beach use the same coast field and wave phase. The two
//! terrain passes meet at a moving edge. Only water uses the baked wave
//! slopes and refraction. Its specular light follows the match sun.

use bevy::ecs::system::SystemParamItem;
use bevy::prelude::*;
use bevy::render::render_resource::{
    binding_types::uniform_buffer, AsBindGroup, AsBindGroupError, BindGroupBuilder,
    BindGroupLayout, BindGroupLayoutEntry, ShaderStages, UniformBuffer, UnpreparedBindingResource,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::render::{Extract, ExtractSchedule, RenderApp};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

use super::{sunlight::Sunlight, terrain::DEPTH_TILES};
use crate::session::SimSession;

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<WaterMaterial>::default(),
            Material2dPlugin::<LandMaterial>::default(),
        ))
        .init_resource::<Tide>()
        .add_systems(PostUpdate, update_tide);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .init_resource::<TideBuffer>()
                .add_systems(ExtractSchedule, upload_tide);
        }
    }
}

// Changing a Material2d asset makes Bevy re-extract every chunk that uses it.
// Keep these assets static and bind one writable uniform to both passes.
#[derive(Asset, TypePath, Clone, Deref, DerefMut)]
pub struct Tidal<T: Asset>(T);

pub type LandMaterial = Tidal<LandLayer>;
pub type WaterMaterial = Tidal<WaterLayer>;

impl<T: Asset> From<T> for Tidal<T> {
    fn from(layer: T) -> Self {
        Self(layer)
    }
}

#[derive(Resource, Default)]
pub struct TideBuffer(UniformBuffer<Vec4>);

const TIDE_BINDING: u32 = 8;

impl<T: Asset + AsBindGroup> AsBindGroup for Tidal<T> {
    type Data = T::Data;
    type Param = (T::Param, Res<'static, TideBuffer>);

    fn label() -> &'static str {
        T::label()
    }

    fn bind_group_data(&self) -> Self::Data {
        self.0.bind_group_data()
    }

    fn build_bind_group(
        &self,
        layout: &BindGroupLayout,
        device: &RenderDevice,
        (params, tide): &mut SystemParamItem<'_, '_, Self::Param>,
        force_no_bindless: bool,
        output: &mut BindGroupBuilder,
    ) -> Result<(), AsBindGroupError> {
        let buffer = tide.0.buffer().ok_or(AsBindGroupError::RetryNextUpdate)?;
        self.0
            .build_bind_group(layout, device, params, force_no_bindless, output)?;
        output.binding_resources.push((
            TIDE_BINDING,
            UnpreparedBindingResource::Buffer(buffer.clone()),
        ));
        Ok(())
    }

    fn bind_group_layout_entries(
        device: &RenderDevice,
        force_no_bindless: bool,
    ) -> Vec<BindGroupLayoutEntry> {
        let mut entries = T::bind_group_layout_entries(device, force_no_bindless);
        entries.push(uniform_buffer::<Vec4>(false).build(TIDE_BINDING, ShaderStages::FRAGMENT));
        entries
    }
}

/// A land layer (sand or grass) cut against the coast field per pixel
/// (`assets/shaders/land.wesl`), so coasts are smooth curves.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct LandLayer {
    /// (texture repeat in tiles, map half side in tiles, coast-field value
    /// where the layer starts to show, value where it is fully shown).
    #[uniform(0)]
    pub params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub ground: Handle<Image>,
    /// The coast field, one texel per tile ([`super::CoastField::image`]).
    #[texture(3)]
    #[sampler(4)]
    pub coast: Handle<Image>,
    /// How the cut-off wanders: (reach either way in coast-field units, the
    /// size of its broad wander in tiles, the reach of its fine raggedness,
    /// unused). Zero reach keeps the grass edge still.
    #[uniform(5)]
    pub wander: Vec4,
    /// (1 with the scenery setting on, else 0; how much the waves wet this
    /// layer: 1 for sand, 0 for grass; lighting enabled; biome or -1 for
    /// a tinted stand-in).
    #[uniform(6)]
    pub look: Vec4,
    /// The water material's current field. Alpha reaches onto the bank.
    #[texture(7)]
    pub currents: Handle<Image>,
}

impl Material2d for LandMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/land.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct WaterLayer {
    /// Linear wave slopes (RG), focused light (B) and foam (A).
    #[texture(0)]
    #[sampler(1)]
    pub ripples: Handle<Image>,
    /// (texture repeat in tiles, map half side in tiles, 1 with the scenery
    /// setting on else 0, biome).
    #[uniform(2)]
    pub params: Vec4,
    /// The coast field, as for [`LandLayer::coast`]: the surf runs
    /// along it.
    #[texture(3)]
    #[sampler(4)]
    pub coast: Handle<Image>,
    /// Current direction and strength in tile space.
    #[texture(6)]
    pub currents: Handle<Image>,
}

impl Material2d for WaterMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/water.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

// All scroll rates and oscillations make whole cycles in 256 seconds.
// Reduce the first tick before converting it so even a long replay keeps
// the fraction. Interpolate across the wrap, never between wrapped endpoints.
fn wave_seconds(previous: u64, tick: u64, alpha: f32, rate: u32) -> f32 {
    let rate = u64::from(rate.max(1));
    let period = 256 * rate;
    if previous >= tick || alpha >= 1. {
        return (tick % period) as f32 / rate as f32;
    }
    let elapsed = (tick - previous) as f64 * f64::from(alpha.clamp(0., 1.));
    let shown = (previous % period) as f64 + elapsed;
    ((shown % period as f64) / rate as f64) as f32
}

pub(super) fn water_time(tick: u64, rate: u32) -> f32 {
    wave_seconds(tick, tick, 1., rate)
}

/// Match seconds, daylight, horizontal sun direction, depth range in tiles.
#[derive(Resource, Default, PartialEq)]
struct Tide(Vec4);

fn update_tide(session: NonSend<SimSession>, sun: Res<Sunlight>, mut tide: ResMut<Tide>) {
    let Some(current) = &session.current else {
        return;
    };
    // The same snapshot pair and fraction as the displayed boats. Pauses
    // hold the fraction, and seeks replace both snapshots at once.
    let before = session.previous.as_ref().map_or(current.tick, |s| s.tick);
    let t = wave_seconds(before, current.tick, session.alpha, session.tick_rate);
    let hour = if sun.enabled { sun.hour } else { 14. };
    let daylight = ((12. - (hour - 12.).abs() - 4.5) / 3.5).clamp(0., 1.);
    let horizontal = ((hour - 12.) / 6.).clamp(-1., 1.) * daylight;
    tide.set_if_neq(Tide(Vec4::new(t, daylight, horizontal, DEPTH_TILES)));
}

fn upload_tide(
    tide: Extract<Res<Tide>>,
    mut buffer: ResMut<TideBuffer>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
) {
    if buffer.0.buffer().is_none() || *buffer.0.get() != tide.0 {
        buffer.0.set(tide.0);
        buffer.0.write_buffer(&device, &queue);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sea_time_tracks_the_snapshot_across_rates_wraps_and_seeks() {
        assert_eq!(water_time(110, 20), 5.5);
        assert_eq!(water_time(330, 60), 5.5);
        assert_eq!(water_time(256 * 20, 20), 0.);
        assert_eq!(water_time(256 * 20 * 75_000 + 110, 20), 5.5);
        assert_eq!(water_time(0, 0), 0.);
    }

    #[test]
    fn waves_advance_each_frame_through_the_wrap_even_late_in_a_replay() {
        let wrap = 256 * 20 * (1_u64 << 46);
        for frame in 0..=6 {
            let t = wave_seconds(wrap - 1, wrap + 1, frame as f32 / 6., 20);
            let expected = ((frame as f64 - 3.) / 60.).rem_euclid(256.) as f32;
            assert!((t - expected).abs() < 0.00002, "{frame}: {t}");
        }
        assert_eq!(wave_seconds(90, 100, -1., 20), 4.5);
        assert_eq!(wave_seconds(90, 100, 2., 20), 5.);
        assert_eq!(wave_seconds(100, 90, 0.5, 20), 4.5);
    }

    #[test]
    fn playback_speed_is_already_in_the_displayed_snapshots() {
        for rate in [20, 60] {
            for speed in [0.5, 1., 2., 4.] {
                for frame in 0..120 {
                    let seconds = frame as f64 * speed / 60.;
                    let ticks = seconds * f64::from(rate);
                    let before = ticks.floor() as u64;
                    let shown = wave_seconds(before, before + 1, ticks.fract() as f32, rate);
                    assert!((shown - seconds as f32).abs() < 1e-6);
                }
            }
        }
    }

    #[test]
    fn the_tide_follows_displayed_time_and_holds_on_pause_without_touching_terrain() {
        let mut app = App::new();
        app.init_resource::<Tide>()
            .insert_resource(Sunlight::default())
            .insert_non_send(SimSession::default())
            .add_systems(PostUpdate, update_tide);
        {
            let mut session = app.world_mut().non_send_mut::<SimSession>();
            session.tick_rate = 20;
            session.show(shared::WorldSnapshot::new(100), true);
            session.show(shared::WorldSnapshot::new(101), false);
        }
        for alpha in [0., 1. / 3., 2. / 3.] {
            app.world_mut().non_send_mut::<SimSession>().alpha = alpha;
            app.update();
            let tide = app.world().resource::<Tide>().0;
            assert!((tide.x - (5. + alpha / 20.)).abs() < 1e-6);
            assert_eq!(tide.yzw(), Vec3::new(1., 1. / 3., DEPTH_TILES));
        }
        // The game can pause between simulation ticks.
        let held = app.world().resource_ref::<Tide>().last_changed();
        app.update();
        assert_eq!(app.world().resource_ref::<Tide>().last_changed(), held);
        app.world_mut()
            .non_send_mut::<SimSession>()
            .show(shared::WorldSnapshot::new(20), true);
        app.update();
        assert_eq!(app.world().resource::<Tide>().0.x, 1.);
    }

    #[test]
    fn surf_and_wet_sand_read_the_same_uniform_and_keep_the_scenery_switch() {
        let water = include_str!("../../assets/shaders/water.wesl");
        let land = include_str!("../../assets/shaders/land.wesl");
        let binding = format!("@binding({TIDE_BINDING}) var<uniform> tide: vec4<f32>;");
        for shader in [water, land] {
            assert!(shader.contains(&binding));
            assert!(
                shader.contains("t * (71.0/256.0) + 1.18*banks + dot(grid, vec2(0.046, -0.023))")
            );
        }
        assert!(water.contains("arrival(grid,banks,tide.x)"));
        assert!(water.contains("if params.z > 0.5"));
        assert!(land.contains("arrival(grid,field.a,tide.x)"));
        assert!(land.contains("if look.x*look.y > 0.5"));
    }
}
