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

    fn fragment_shader() -> Option<ShaderRef> {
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

// Pole top, vector to fly corner, vertical drop, then a bit per interior
// vertex. The exporter excludes the silhouette, mast and occluding scenery.
#[derive(serde::Deserialize)]
struct Panel {
    frame: [f32; 5],
    rows: Vec<u32>,
}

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

impl Panel {
    // Integer, ground-relative world pixels. Match cloth_rows in wind.py.
    fn bounds(&self) -> (IVec2, IVec2) {
        let [x, y, dx, dy, h] = self.frame;
        let low = Vec2::new(x.min(x + dx), y.min(y + dy) - h);
        let high = Vec2::new(x.max(x + dx), y.max(y + dy));
        (low.floor().as_ivec2(), high.ceil().as_ivec2())
    }

    fn interior(&self, col: i32, row: i32) -> bool {
        (0..32).contains(&col)
            && self
                .rows
                .get(row as usize)
                .is_some_and(|r| r & (1 << col) != 0)
    }

    fn flex(&self, p: Vec2) -> Option<[f32; 4]> {
        let offset = p.as_ivec2() - self.bounds().0;
        let (i, j) = (offset.x, offset.y);
        if !self.interior(i, j) {
            return None;
        }
        // Limit displacement by the distance to pinned fabric. Avoid folding
        // triangles over the fixed outline, even in a strong gust.
        let mut depth = 1;
        for radius in 1..=2 {
            if !(j - radius..=j + radius)
                .all(|row| (i - radius..=i + radius).all(|col| self.interior(col, row)))
            {
                break;
            }
            depth += 1;
        }
        let [x, y, dx, dy, h] = self.frame;
        let u = ((p.x - x) / dx).clamp(0., 1.);
        let v = ((y + dy * u - p.y) / h).clamp(0., 1.);
        let free = (u * 1.35).min(1.) * (dx.abs() / 11.).min(1.);
        Some([free * depth as f32 / 3., u, v, free])
    }
}

fn fabric(p: Vec2, panels: &[Panel]) -> [f32; 4] {
    panels
        .iter()
        .find_map(|panel| panel.flex(p))
        .unwrap_or_default()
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
    for panel in panels {
        // Include the fixed perimeter. Without it a triangle can stretch
        // from a moving vertex across an entire roof.
        let (min, max) = panel.bounds();
        xs.extend((min.x..=max.x).map(|i| i as f32));
        ys.extend((min.y..=max.y).map(|i| i as f32));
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
    fn the_outline_and_foreground_objects_are_pinned() {
        for dx in [-12., 12.] {
            let mut panel = Panel {
                frame: [0., 40., dx, 0., 20.],
                rows: vec![0b1111_1111_1110; 21],
            };
            panel.rows[0] = 0;
            panel.rows[20] = 0;
            panel.rows[10] &= !(1 << 6); // A post in front of the cloth.
            let panels = [panel];
            let weight = |u, y| fabric(Vec2::new(dx * u, y), &panels)[0];
            assert_eq!(weight(0., 30.), 0.);
            assert_eq!(weight(1., 30.), 0.);
            assert_eq!(weight(0.5, 30.), 0.);
            assert_eq!(weight(0.5, 20.), 0.);
            assert_eq!(weight(1.25, 26.), 0.);
            assert!(weight(0.75, 26.) > weight(0.25, 26.));
            assert!(weight(0.5, 31.) < weight(0.5, 33.));
        }
    }

    #[test]
    fn eaves_in_front_of_a_stable_flag_stay_fixed() {
        let panels = &catalog()["stable_mediterranean_ancient"];
        for y in [22., 23.] {
            assert_eq!(fabric(Vec2::new(-37., y), panels), [0.; 4]);
            assert!(fabric(Vec2::new(-39., y), panels)[0] > 0.);
        }
    }

    #[test]
    fn an_entrance_flag_cannot_pull_a_triangle_across_the_roof() {
        use bevy::mesh::VertexAttributeValues;
        let flags = &catalog()["town_center_mediterranean_ancient"];
        let mesh = surface(Vec2::splat(360.), Anchor::CENTER, flags);
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("missing positions");
        };
        let Some(VertexAttributeValues::Float32x4(weights)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("missing wind weights");
        };
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("missing triangles");
        };
        // The fabric sits over the well and the tiled roof. Even a perfectly
        // masked vertex would tug on those surfaces with a long triangle.
        let mut moving = [false; 2];
        for tri in indices.chunks_exact(3) {
            for &i in tri {
                if weights[i as usize][0] == 0. {
                    continue;
                }
                let p = Vec3::from(points[i as usize]);
                if p.x > 0. {
                    moving[usize::from(p.x > 60.)] = true;
                }
                for &j in tri {
                    let span = (p - Vec3::from(points[j as usize])).abs();
                    assert!(
                        span.max_element() <= 1.,
                        "moving vertex at {p} spans {span}"
                    );
                }
            }
        }
        assert_eq!(moving, [true, true]);
    }

    #[test]
    fn only_the_upper_branches_can_flex() {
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
            "missile_silo",
            "town_center_asian",
        ] {
            assert!(catalog().contains_key(look));
        }
        for key in sunlight::frames().keys().filter(|key| {
            key.starts_with("town_center")
                && (key.ends_with("_industrial") || key.ends_with("_modern"))
        }) {
            assert_eq!(catalog()[key].len(), 2, "both entrance flags on {key}");
        }
        for (key, panels) in catalog() {
            assert!(sunlight::frames().contains_key(key), "{key}");
            assert!(!panels.is_empty());
            for panel in panels {
                let [x, y, dx, dy, h] = panel.frame;
                assert!(x.is_finite() && y.is_finite() && dy.is_finite());
                assert!(dx.abs() >= 4.5 && h > 0., "{key}");
                let (lo, hi) = panel.bounds();
                assert_eq!(panel.rows.len(), (hi.y - lo.y + 1) as usize, "{key}");
                assert!(panel.rows.iter().any(|r| *r != 0), "{key}");
                assert!(
                    panel
                        .rows
                        .iter()
                        .all(|r| r & 1 == 0 && r >> (hi.x - lo.x) == 0),
                    "{key}"
                );
                assert_eq!(panel.rows[0] | panel.rows.last().unwrap(), 0, "{key}");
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
