//! Bend the original sprites in place. The paint and its team mask share
//! geometry and time. Nothing moves the sim root or adds a second draw.
use std::collections::HashMap;
use std::sync::OnceLock;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, MeshTag, MeshVertexBufferLayoutRef, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite::Anchor;
use bevy::sprite_render::{Material2dKey, Material2dPipeline};

use super::sunlight;
use crate::game_state::GameState;
use crate::overlays::TeamLayer;
use crate::presentation::SimVisual;
use crate::session::SimSession;
use crate::settings::Settings;

pub(super) struct WindPlugin;
impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(SpriteMaterialPlugin::<Breeze>::default())
            .add_systems(
                Update,
                (prepare, flutter)
                    .chain()
                    .after(crate::overlays::sync_team_layers)
                    .before(sunlight::protect_colors)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            );
    }
}

#[derive(Asset, Reflect, AsBindGroup, Clone)]
#[bind_group_data(TeamPass)]
pub(super) struct Breeze {
    team: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(super) struct TeamPass(bool);
impl From<&Breeze> for TeamPass {
    fn from(m: &Breeze) -> Self {
        Self(m.team)
    }
}

impl MaterialExtension2d for Breeze {
    fn vertex_shader() -> Option<ShaderRef> {
        Some("shaders/wind.wesl".into())
    }

    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            sunlight::preserve_color(desc);
        }
        Ok(())
    }
}

// Pole top, vector to fly corner, vertical drop. World pixels from ground.
type Panel = [f32; 5];

fn catalog() -> &'static HashMap<String, Vec<Panel>> {
    static PANELS: OnceLock<HashMap<String, Vec<Panel>>> = OnceLock::new();
    PANELS.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/data/wind.json"))
            .expect("cloth coordinates")
    })
}

#[derive(Component)]
struct Rig {
    still: Handle<Mesh>,
    bending: Handle<Mesh>,
    team: bool,
}

#[allow(clippy::type_complexity)]
fn prepare(
    mut commands: Commands,
    sprites: Query<
        (Entity, &Sprite, &Anchor, &Mesh2d, Has<TeamLayer>),
        (Added<Mesh2d>, Or<(With<SimVisual>, With<TeamLayer>)>),
    >,
    mut cache: Local<HashMap<String, Handle<Mesh>>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    for (entity, sprite, anchor, mesh, team) in &sprites {
        let Some(size) = sprite.custom_size else {
            continue;
        };
        let Some(stem) = sprite
            .image
            .path()
            .and_then(|p| p.path().file_stem())
            .and_then(|s| s.to_str())
        else {
            continue;
        };
        let name = stem
            .strip_suffix("_base")
            .or_else(|| stem.strip_suffix("_team"))
            .unwrap_or(stem);
        let panels = match catalog().get(name) {
            Some(panels) => panels.as_slice(),
            None if name.starts_with("tree_") => &[],
            None => continue,
        };
        let bending = cache
            .entry(name.to_owned())
            .or_insert_with(|| meshes.add(surface(size, *anchor, panels)));
        commands.entity(entity).insert(Rig {
            still: mesh.0.clone(),
            bending: bending.clone(),
            team,
        });
    }
}

// Use the same clock as production insets. Whole cycles in 32 seconds in
// the shader make the wrap seamless, including when seeking a long replay.
fn clock(tick: u64, rate: u32) -> u32 {
    let rate = u64::from(rate.max(1));
    ((tick % (32 * rate)) * 1000 / rate) as u32
}

fn flutter(
    mut commands: Commands,
    settings: Res<Settings>,
    session: NonSend<SimSession>,
    mut materials: ResMut<Assets<Breeze>>,
    mut handles: Local<Option<[Handle<Breeze>; 2]>>,
    mut rigs: Query<(
        Entity,
        &Rig,
        &mut Mesh2d,
        &ViewVisibility,
        &Sprite,
        Option<&mut MeshTag>,
    )>,
) {
    let time = clock(session.tick(), session.tick_rate);
    for (entity, rig, mut mesh, view, sprite, tag) in &mut rigs {
        if !settings.scenery || sprite.color.alpha() < 1.0 {
            if tag.is_some() {
                mesh.0 = rig.still.clone();
                commands
                    .entity(entity)
                    .remove::<(SpriteMaterial<Breeze>, MeshTag)>();
            }
            continue;
        }
        if !view.get() {
            continue;
        }
        if let Some(mut tag) = tag {
            if tag.value != time {
                tag.value = time;
            }
            continue;
        }
        let handles =
            handles.get_or_insert_with(|| [false, true].map(|team| materials.add(Breeze { team })));
        mesh.0 = rig.bending.clone();
        commands
            .entity(entity)
            .remove::<SpriteMaterial<sunlight::PreserveColor>>()
            .insert((
                MeshTag::new(time),
                SpriteMaterial(handles[usize::from(rig.team)].clone()),
            ));
    }
}

// Keep the mast fixed and ease back to zero just outside the embroidered
// edge. The shader receives flexibility, two fabric coordinates and kind.
fn cloth(p: Vec2, [x, y, dx, dy, h]: Panel) -> [f32; 4] {
    let u = (p.x - x) / dx;
    let across = u.clamp(0., 1.);
    let down = y + dy * across - p.y;
    let distance = ((u - 1.) * dx.abs()).max(-down).max(down - h);
    let free = ((across - 0.1) / 0.9).max(0.) * (dx.abs() / 11.).min(1.);
    let weight = free * (1. - (distance - 0.5).max(0.) / 4.).max(0.);
    [weight, across, (down / h).clamp(0., 1.), 1.]
}

// A row of standards can overlap in projection. A neighbouring flag's
// free edge must never pull another pole along with it.
fn fabric(p: Vec2, panels: &[Panel]) -> [f32; 4] {
    let mut best = [0.; 4];
    let mut clearance: f32 = 1.;
    for &[x, y, dx, dy, h] in panels {
        let candidate = cloth(p, [x, y, dx, dy, h]);
        if candidate[0] > best[0] {
            best = candidate;
        }
        if (y - h - 5.0..=y + 3.0).contains(&p.y) {
            clearance = clearance.min((p.x - x).abs() / 2.);
        }
    }
    best[0] *= clearance;
    best
}

fn canopy(uv: Vec2, height: f32) -> [f32; 4] {
    let flex = ((height - 0.22) / 0.78).clamp(0., 1.);
    [flex * flex.sqrt(), uv.x, uv.y, -1.]
}

fn surface(size: Vec2, anchor: Anchor, panels: &[Panel]) -> Mesh {
    let low = -(anchor.0 + Vec2::splat(0.5)) * size;
    let high = low + size;
    let mut xs = vec![low.x, high.x];
    let mut ys = vec![low.y, high.y];
    if panels.is_empty() {
        xs.extend((1..6).map(|i| low.x + size.x * i as f32 / 6.));
        ys.extend((1..8).map(|i| low.y + size.y * i as f32 / 8.));
    }
    for &[x, y, dx, dy, h] in panels {
        xs.extend((0..=6).map(|i| x + dx * i as f32 / 6.));
        xs.extend([x + dx + dx.signum(), x + dx + dx.signum() * 5.]);
        let bottom = y + dy.min(0.) - h - 5.;
        let span = dy.abs() + h + 10.;
        let rows = if span < 25. { 9 } else { 16 };
        ys.extend((0..=rows).map(|i| bottom + span * i as f32 / rows as f32));
    }
    for (axis, min, max) in [(&mut xs, low.x, high.x), (&mut ys, low.y, high.y)] {
        axis.retain(|x| *x >= min && *x <= max);
        axis.sort_unstable_by(f32::total_cmp);
        axis.dedup();
    }
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    let mut weights = Vec::new();
    let mut indices = Vec::new();
    let n = xs.len() as u32;
    for (row, &y) in ys.iter().enumerate() {
        for (col, &x) in xs.iter().enumerate() {
            let p = Vec2::new(x, y);
            let uv = (p - low) / size;
            let weight = if panels.is_empty() {
                canopy(uv, y / high.y)
            } else {
                fabric(p, panels)
            };
            positions.push([x, y, 0.]);
            uvs.push([uv.x, 1. - uv.y]);
            weights.push(weight);
            if row > 0 && col > 0 {
                let i = (row as u32 - 1) * n + col as u32 - 1;
                indices.extend([i, i + 1, i + n, i + n, i + 1, i + n + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, weights)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_free_end_and_upper_branches_can_flex() {
        for dx in [-14., 14.] {
            let panel = [0., 40., dx, -4., 20.];
            assert_eq!(cloth(Vec2::new(0., 30.), panel)[0], 0.);
            assert_eq!(cloth(Vec2::new(dx, 26.), panel)[0], 1.);
            assert_eq!(cloth(Vec2::new(dx, 10.), panel)[0], 0.);
            assert_eq!(cloth(Vec2::new(1.5 * dx, 26.), panel)[0], 0.);
        }
        let row = [[0., 10., 7., 3., 5.], [6., 13., 7., 3., 5.]];
        assert_eq!(fabric(Vec2::new(6., 10.), &row)[0], 0.);
        assert!(fabric(Vec2::new(4., 10.), &row)[0] > 0.);
        for y in [-0.3, 0., 0.2] {
            assert_eq!(canopy(Vec2::ZERO, y)[0], 0.);
        }
        assert!(canopy(Vec2::ONE, 1.)[0] > 0.99);
    }

    #[test]
    fn the_clock_uses_sim_seconds_and_wraps_without_drift() {
        assert_eq!(clock(17, 20), 850);
        assert_eq!(clock(17, 20), clock(51, 60));
        assert_eq!(clock(17, 20), clock(20 * 32 * 100_000 + 17, 20));
        assert_eq!(clock(32 * 20, 20), 0);
    }

    #[test]
    fn registered_panels_have_visible_cloth_and_a_matching_world_sprite() {
        for look in [
            "barracks",
            "barracks_industrial",
            "barracks_modern",
            "town_center_asian",
            "town_center_major_industrial",
            "town_center_major_mediterranean_industrial",
            "town_center_major_asian_industrial",
            "town_center_major_modern",
            "town_center_major_mediterranean_modern",
            "town_center_major_asian_modern",
        ] {
            assert!(catalog().contains_key(look));
        }
        for (key, panels) in catalog() {
            assert!(sunlight::frames().contains_key(key), "{key}");
            assert!(!panels.is_empty());
            for &[x, y, dx, dy, h] in panels {
                assert!(x.is_finite() && y.is_finite() && dy.is_finite());
                assert!(dx.abs() >= 4.5 && h > 0., "{key}");
            }
        }
    }

    #[test]
    fn scenery_toggle_restores_the_team_layer_and_never_doubles_it() {
        let mut app = App::new();
        app.init_resource::<Assets<Breeze>>()
            .init_resource::<Assets<sunlight::PreserveColor>>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Settings>()
            .init_resource::<sunlight::Sunlight>()
            .insert_non_send(SimSession::default())
            .add_systems(Update, (flutter, sunlight::protect_colors).chain());
        let world = app.world_mut();
        world.resource_mut::<sunlight::Sunlight>().enabled = true;
        let still = Handle::<Mesh>::default();
        let bending = world.resource_mut::<Assets<Mesh>>().add(surface(
            Vec2::splat(150.),
            Anchor::CENTER,
            &catalog()["barracks"],
        ));
        let id = world
            .spawn((
                TeamLayer { tint: Color::WHITE },
                Sprite::default(),
                ViewVisibility::VISIBLE,
                Mesh2d(still.clone()),
                Rig {
                    still: still.clone(),
                    bending: bending.clone(),
                    team: true,
                },
            ))
            .id();
        for (scenery, alpha, moving) in [
            (false, 1., false),
            (true, 0.97, false),
            (true, 1., true),
            (false, 1., false),
            (true, 1., true),
            (true, 0.5, false),
        ] {
            app.world_mut().resource_mut::<Settings>().scenery = scenery;
            app.world_mut()
                .get_mut::<Sprite>(id)
                .unwrap()
                .color
                .set_alpha(alpha);
            app.update();
            let e = app.world().entity(id);
            assert_eq!(e.contains::<MeshTag>(), moving);
            assert_eq!(e.contains::<SpriteMaterial<Breeze>>(), moving);
            assert_eq!(
                e.contains::<SpriteMaterial<sunlight::PreserveColor>>(),
                !moving
            );
            assert_eq!(
                &e.get::<Mesh2d>().unwrap().0,
                if moving { &bending } else { &still }
            );
        }
    }
}
