//! Animation insets on completed buildings. The root owns the static fallback,
//! selection bounds, fog and lifetime. Only these small children change cells.
use std::collections::HashMap;
use std::sync::OnceLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use shared::{BuildingType, EntityType, PlayerId, ProductionQueueState, QueueKind};

use crate::input::SelectionState;
use crate::presentation::SimVisual;
use crate::session::{SimSession, DEFAULT_TICK_RATE};
use crate::settings::Settings;

#[derive(serde::Deserialize)]
struct Clip {
    image: String,
    center: [f32; 2],
    size: [f32; 2],
    cell: [u32; 2],
    columns: u32,
    frames: u32,
    ticks: u32,
}

fn catalog() -> &'static HashMap<String, Vec<Clip>> {
    static CLIPS: OnceLock<HashMap<String, Vec<Clip>>> = OnceLock::new();
    CLIPS.get_or_init(|| {
        serde_json::from_str(include_str!("../../assets/activity/clips.json"))
            .expect("building animation manifest")
    })
}

impl Clip {
    fn rect(&self, tick: u64, seed: u64) -> Rect {
        // A replay can seek directly to any pose. Two nearby lots should
        // rarely be on the same beat, even if built at the same time.
        let period = u64::from(self.ticks);
        let phase = (tick % period + seed % period) % period;
        let frame = (phase * u64::from(self.frames) / period) as u32;
        let size = UVec2::from(self.cell).as_vec2();
        let index = UVec2::new(frame % self.columns, frame / self.columns);
        // Two transparent texels on all four sides keep linear filtering
        // out of the neighbouring frame.
        let min = index.as_vec2() * (size + 4.) + 2.;
        Rect::from_corners(min, min + size)
    }
}

#[derive(Component)]
pub(crate) struct Activity {
    clips: &'static [Clip],
    layers: Vec<Entity>,
}

impl Activity {
    // Presentation replaces the entire root on a culture, owner or art
    // change. Resolve by the actual image so fallbacks also match.
    pub(crate) fn for_sprite(sprite: &Sprite) -> Option<Self> {
        let stem = sprite.image.path()?.path().file_stem()?.to_str()?;
        let clips = catalog().get(stem.strip_suffix("_base")?)?;
        Some(Self {
            clips,
            layers: Vec::new(),
        })
    }
}

fn training(
    owner: Option<PlayerId>,
    viewer: PlayerId,
    queue: Option<&ProductionQueueState>,
) -> bool {
    owner == Some(viewer)
        && queue
            .and_then(|q| q.items.first())
            .is_some_and(|item| matches!(item.kind, QueueKind::Unit(_)))
}

#[allow(clippy::type_complexity)]
pub(super) fn animate(
    mut commands: Commands,
    settings: Res<Settings>,
    server: Res<AssetServer>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut roots: Query<(
        Entity,
        &SimVisual,
        &Sprite,
        &Visibility,
        &ViewVisibility,
        &mut Activity,
    )>,
    mut layers: Query<(&mut Sprite, &mut Visibility), Without<SimVisual>>,
) {
    let Some(world) = &session.current else {
        return;
    };
    let tick = world.tick * u64::from(DEFAULT_TICK_RATE) / u64::from(session.tick_rate.max(1));
    for (root, visual, base, visibility, view, mut activity) in &mut roots {
        if !settings.scenery {
            for child in activity.layers.drain(..) {
                commands.entity(child).despawn();
            }
            continue;
        }
        // Inherit the parent's fog. Offscreen lots neither fetch new sheets
        // nor pay for frame updates.
        if !view.get() && activity.layers.is_empty() {
            continue;
        }
        let active = visual.revealed
            && *visibility != Visibility::Hidden
            && base.color.alpha() >= 0.999
            && (visual.kind != EntityType::Building(BuildingType::Barracks)
                || world
                    .entities
                    .binary_search_by_key(&visual.sim_id, |e| e.id)
                    .is_ok_and(|i| {
                        let lot = &world.entities[i];
                        training(
                            lot.owner,
                            selection.active_player,
                            lot.production_queue.as_ref(),
                        )
                    }));
        if !active {
            for &child in &activity.layers {
                if let Ok((_, mut shown)) = layers.get_mut(child) {
                    shown.set_if_neq(Visibility::Hidden);
                }
            }
            continue;
        }
        if !view.get() {
            continue;
        }
        let clips = activity.clips;
        for (index, clip) in clips.iter().enumerate() {
            let seed = visual
                .sim_id
                .0
                .wrapping_mul(37)
                .wrapping_add(index as u64 * 19);
            let rect = Some(clip.rect(tick, seed));
            if let Some(&child) = activity.layers.get(index) {
                if let Ok((mut sprite, mut shown)) = layers.get_mut(child) {
                    shown.set_if_neq(Visibility::Inherited);
                    if sprite.rect != rect {
                        sprite.rect = rect;
                    }
                }
                continue;
            }
            let image = server
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.asset_usage = RenderAssetUsages::RENDER_WORLD;
                })
                .load(format!("activity/{}.png", clip.image));
            let [x, y] = clip.center;
            let child = commands
                .spawn((
                    Sprite {
                        image,
                        rect,
                        custom_size: Some(Vec2::from(clip.size)),
                        ..default()
                    },
                    // Between the base and team trim, below the lighting pass.
                    Transform::from_xyz(x, y, 0.000005),
                    ChildOf(root),
                ))
                .id();
            activity.layers.push(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{QueueItem, UnitType};

    #[test]
    fn insets_follow_the_parent_fog_clock_and_scenery_setting() {
        use shared::{EntityId, WorldSnapshot};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Settings>()
            .init_resource::<SelectionState>()
            .insert_non_send(SimSession::default())
            .add_systems(Update, animate);
        let world = app.world_mut();
        world.non_send_mut::<SimSession>().current = Some(WorldSnapshot::new(1));
        let image = world
            .resource::<AssetServer>()
            .load("sprites/buildings/stable_base.png");
        let sprite = Sprite::from_image(image);
        let activity = Activity::for_sprite(&sprite).unwrap();
        let root = world
            .spawn((
                sprite,
                activity,
                ViewVisibility::HIDDEN,
                SimVisual {
                    sim_id: EntityId(3),
                    kind: EntityType::Building(BuildingType::Stable),
                    revealed: true,
                    pick: Rect::default(),
                    occludes: true,
                },
            ))
            .id();
        app.update();
        assert!(app.world().get::<Activity>(root).unwrap().layers.is_empty());
        app.world_mut()
            .entity_mut(root)
            .insert(ViewVisibility::VISIBLE);
        app.world_mut()
            .get_mut::<Sprite>(root)
            .unwrap()
            .color
            .set_alpha(0.8);
        app.update();
        assert!(app.world().get::<Activity>(root).unwrap().layers.is_empty());
        app.world_mut()
            .get_mut::<Sprite>(root)
            .unwrap()
            .color
            .set_alpha(1.0);
        app.update();
        let child = app.world().get::<Activity>(root).unwrap().layers[0];
        let pose = |app: &App| app.world().get::<Sprite>(child).unwrap().rect.unwrap();
        let first = pose(&app);
        app.update();
        assert_eq!(first, pose(&app));
        app.world_mut()
            .non_send_mut::<SimSession>()
            .current
            .as_mut()
            .unwrap()
            .tick += 8;
        app.update();
        assert_ne!(first, pose(&app));
        app.world_mut().get_mut::<SimVisual>(root).unwrap().revealed = false;
        app.update();
        assert_eq!(
            app.world().get::<Visibility>(child),
            Some(&Visibility::Hidden)
        );
        app.world_mut().resource_mut::<Settings>().scenery = false;
        app.update();
        assert!(app.world().get_entity(child).is_err());
        assert!(app.world().get::<Sprite>(root).is_some());
    }

    #[test]
    fn only_local_training_at_the_head_of_the_queue_is_visible() {
        let owner = PlayerId(1);
        let mut queue = ProductionQueueState {
            items: vec![],
            rally: None,
        };
        assert!(!training(Some(owner), owner, None));
        assert!(!training(Some(owner), owner, Some(&queue)));
        let item = |kind| QueueItem {
            kind,
            ticks_remaining: 10,
            total_ticks: 50,
        };
        queue.items.push(item(QueueKind::Unit(UnitType::Infantry)));
        assert!(training(Some(owner), owner, Some(&queue)));
        assert!(!training(Some(owner), PlayerId(2), Some(&queue)));
        assert!(!training(None, owner, Some(&queue)));
        queue
            .items
            .insert(0, item(QueueKind::Research("drill".into())));
        assert!(!training(Some(owner), owner, Some(&queue)));
    }

    #[test]
    fn animation_cells_loop_without_spilling_into_the_gutter() {
        for (name, clips) in catalog() {
            assert!(!clips.is_empty(), "{name}");
            for clip in clips {
                assert!(clip.columns > 0 && clip.ticks >= clip.frames && clip.frames > 1);
                let first = clip.rect(0, 0);
                assert_eq!(first.min, Vec2::splat(2.));
                assert_eq!(first, clip.rect(clip.ticks.into(), 0));
                assert_eq!(clip.rect(7, 37), clip.rect(44, 0));
                let mut cells = Vec::new();
                for t in 0..u64::from(clip.ticks) {
                    let rect = clip.rect(t, 0);
                    if cells.last() != Some(&rect) {
                        assert!(!cells.contains(&rect));
                        cells.push(rect);
                    }
                }
                assert_eq!(cells.len(), clip.frames as usize, "{name}");
            }
        }
    }

    #[test]
    fn manifest_matches_shipped_buildings_and_sheets() {
        use std::io::Read;
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for (name, clips) in catalog() {
            assert!(
                assets
                    .join(format!("sprites/buildings/{name}_base.png"))
                    .is_file(),
                "{name}"
            );
            for clip in clips {
                let mut header = [0; 24];
                std::fs::File::open(assets.join(format!("activity/{}.png", clip.image)))
                    .unwrap()
                    .read_exact(&mut header)
                    .unwrap();
                let width = u32::from_be_bytes(header[16..20].try_into().unwrap());
                let height = u32::from_be_bytes(header[20..24].try_into().unwrap());
                assert_eq!(width, (clip.cell[0] + 4) * clip.columns, "{name}");
                assert_eq!(
                    height,
                    (clip.cell[1] + 4) * clip.frames.div_ceil(clip.columns),
                    "{name}"
                );
                assert!(width.max(height) <= 2048);
            }
        }
        for era in ["", "_ancient"] {
            for culture in ["", "_asian", "_mediterranean"] {
                for kind in ["stable", "lumber_mill", "barracks", "smelter", "market"] {
                    assert!(catalog().contains_key(&format!("{kind}{culture}{era}")));
                }
            }
        }
        for era in ["industrial", "modern"] {
            for culture in ["", "_asian", "_mediterranean"] {
                let market = format!("market{culture}_{era}");
                assert_eq!(catalog()[&market][0].image, market);
            }
            for kind in ["barracks", "smelter"] {
                assert!(catalog().contains_key(&format!("{kind}_{era}")));
            }
        }
        assert!(catalog().contains_key("stable_industrial"));
    }
}
