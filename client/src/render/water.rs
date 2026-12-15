//! The sea and the beach use the same coast field and wave phase. The two
//! terrain passes meet at a moving edge. Only water uses the baked wave
//! slopes and refraction. Its specular light follows the match sun.

use bevy::prelude::*;

use super::sunlight::Sunlight;
use crate::session::SimSession;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};

pub struct WaterPlugin;

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            Material2dPlugin::<WaterMaterial>::default(),
            Material2dPlugin::<LandMaterial>::default(),
        ))
        .add_systems(PostUpdate, update_tide);
    }
}

/// A land layer (sand or grass) cut against the coast field per pixel
/// (`assets/shaders/land.wesl`), so coasts are smooth curves.
#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct LandMaterial {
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
    /// time in seconds on sand). Zero reach keeps the grass edge still.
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
pub struct WaterMaterial {
    /// Linear wave slopes (RG), focused light (B) and foam (A).
    #[texture(0)]
    #[sampler(1)]
    pub ripples: Handle<Image>,
    /// (texture repeat in tiles, map half side in tiles, 1 with the scenery
    /// setting on else 0, depth range in tiles).
    #[uniform(2)]
    pub params: Vec4,
    /// The coast field, as for [`LandMaterial::coast`]: the surf runs
    /// along it.
    #[texture(3)]
    #[sampler(4)]
    pub coast: Handle<Image>,
    /// Match seconds, daylight, sun direction along the horizon, biome.
    #[uniform(5)]
    pub tide: Vec4,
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
// Wrap in integer ticks before conversion, even when seeking a long replay.
pub(super) fn water_time(tick: u64, rate: u32) -> f32 {
    let rate = u64::from(rate.max(1));
    (tick % (256 * rate)) as f32 / rate as f32
}

fn update_tide(
    session: NonSend<SimSession>,
    sun: Res<Sunlight>,
    mut water: ResMut<Assets<WaterMaterial>>,
    mut land: ResMut<Assets<LandMaterial>>,
) {
    if session.current.is_none() {
        return;
    }
    let t = water_time(session.tick(), session.tick_rate);
    let hour = if sun.enabled { sun.hour } else { 14. };
    let daylight = ((12. - (hour - 12.).abs() - 4.5) / 3.5).clamp(0., 1.);
    let horizontal = ((hour - 12.) / 6.).clamp(-1., 1.) * daylight;
    let sky = Vec3::new(t, daylight, horizontal);
    // Only dirty a material on a new pose. Leave all grass materials alone.
    let changed = water
        .iter()
        .filter_map(|(id, m)| {
            let pose = sky.extend(m.tide.w);
            (m.tide != pose).then_some((id, pose))
        })
        .collect::<Vec<_>>();
    for (id, pose) in changed {
        if let Some(mut m) = water.get_mut(id) {
            m.tide = pose;
        }
    }
    let changed = land
        .iter()
        .filter_map(|(id, m)| (m.look.y > 0. && m.look.x > 0. && m.wander.w != t).then_some(id))
        .collect::<Vec<_>>();
    for id in changed {
        if let Some(mut m) = land.get_mut(id) {
            m.wander.w = t;
        }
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
    fn a_seek_updates_water_and_wet_sand_together_and_preserves_the_biome() {
        let mut app = App::new();
        let mut water = Assets::default();
        let sea = water.add(WaterMaterial {
            params: Vec4::ZERO,
            ripples: default(),
            currents: default(),
            coast: default(),
            tide: Vec4::W * 2.,
        });
        let mut land = Assets::default();
        let layers = [Vec4::ONE, Vec4::X, Vec4::Y].map(|look| {
            land.add(LandMaterial {
                params: Vec4::ZERO,
                ground: default(),
                coast: default(),
                currents: default(),
                wander: Vec4::ZERO,
                look,
            })
        });
        app.insert_resource(water)
            .insert_resource(land)
            .insert_resource(Sunlight::default())
            .insert_non_send(SimSession::default())
            .add_systems(PostUpdate, update_tide);
        for tick in [75, 75, 20] {
            let t = {
                let mut session = app.world_mut().non_send_mut::<SimSession>();
                session.show(shared::WorldSnapshot::new(tick), true);
                tick as f32 / session.tick_rate as f32
            };
            app.update();
            let water = app.world().resource::<Assets<WaterMaterial>>();
            let land = app.world().resource::<Assets<LandMaterial>>();
            assert_eq!(water.get(&sea).unwrap().tide.x, t);
            assert_eq!(water.get(&sea).unwrap().tide.w, 2.);
            // Wet sand, grass, then sand with scenery disabled.
            assert_eq!(
                layers.each_ref().map(|h| land.get(h).unwrap().wander.w),
                [t, 0., 0.]
            );
        }
    }
}
