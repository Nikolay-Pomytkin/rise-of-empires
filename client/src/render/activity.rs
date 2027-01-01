//! Animation insets on completed buildings. The root owns the static fallback,
//! selection bounds, fog and lifetime. Only these small children change cells.
//!
//! An anti-air gun is one too, on the building's picture without it. Its
//! cells are headings, and it shows the one toward what the gun shoots at.
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use shared::{
    BuildingType, EntityId, EntityType, PlayerId, ProductionQueueState, QueueKind, WorldSnapshot,
};

use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::overlays::team_tint;
use crate::presentation::SimVisual;
use crate::session::{SimSession, DEFAULT_TICK_RATE};
use crate::settings::Settings;

mod drill;
use drill::{Drill, Order};

#[derive(serde::Deserialize)]
struct Clip {
    image: String,
    center: [f32; 2],
    size: [f32; 2],
    cell: [u32; 2],
    columns: u32,
    frames: u32,
    ticks: u32,
    /// The colours of its owner on it, frame for frame. Only a gun that aims
    /// has any: its frames are headings, from +x round to the left.
    #[serde(default)]
    team: Option<Box<Clip>>,
}

/// The way an anti-air gun points until there is something to shoot at, and
/// how fast it turns, in radians and in radians a second.
pub(crate) const AT_REST: f32 = 303.0 * PI / 180.0;
const TURNS: f32 = 5.0;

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
        self.cell_rect((phase * u64::from(self.frames) / period) as u32)
    }

    /// The cell nearest to this heading.
    fn toward(&self, heading: f32) -> Rect {
        let step = TAU / self.frames as f32;
        let nearest = (heading / step).round() as i64;
        self.cell_rect(nearest.rem_euclid(self.frames.into()) as u32)
    }

    fn cell_rect(&self, frame: u32) -> Rect {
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
    /// The way a gun points.
    heading: f32,
    drill: Drill,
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
            heading: AT_REST,
            drill: Drill::default(),
        })
    }

    pub(crate) fn clear_layers(&mut self, commands: &mut Commands) {
        for child in self.layers.drain(..) {
            commands.entity(child).despawn();
        }
    }

    /// The way the gun on it points.
    pub(crate) fn heading(&self) -> f32 {
        self.heading
    }

    /// Whether it is a gun. Then it isn't scenery.
    fn aims(&self) -> bool {
        self.clips.iter().any(|clip| clip.team.is_some())
    }
}

/// The owner's colours on a part that moves. Not a `TeamLayer`, which is kept
/// the size of its building's whole picture.
#[derive(Component)]
pub(crate) struct Colours;

/// Aiming insets (the barrel and its paint) fall with the gun pit.
#[derive(Component)]
pub(crate) struct GunLayer;

/// `from` turned toward `to`, by `most` at the most and the shorter way
/// round.
fn turned(from: f32, to: f32, most: f32) -> f32 {
    let off = (to - from + PI).rem_euclid(TAU) - PI;
    (from + off.clamp(-most, most)).rem_euclid(TAU)
}

/// The way to what `building` shoots at, if it does.
fn aim(world: &WorldSnapshot, building: EntityId) -> Option<f32> {
    let find = |id: EntityId| {
        let index = world.entities.binary_search_by_key(&id, |e| e.id).ok()?;
        Some(&world.entities[index])
    };
    let gun = find(building)?;
    let target = find(gun.combat?.target)?;
    let off = |axis: usize| target.position[axis] - gun.position[axis];
    Some(off(2).atan2(off(0)))
}

fn training(
    owner: Option<PlayerId>,
    viewer: PlayerId,
    queue: Option<&ProductionQueueState>,
) -> Order {
    if owner != Some(viewer) {
        Order::Hidden
    } else if queue
        .and_then(|q| q.items.first())
        .is_some_and(|item| matches!(item.kind, QueueKind::Unit(_)))
    {
        Order::Train
    } else {
        Order::Dismiss
    }
}

#[allow(clippy::type_complexity)]
pub(super) fn animate(
    mut commands: Commands,
    settings: Res<Settings>,
    server: Res<AssetServer>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    (time, state): (Res<Time>, Res<State<GameState>>),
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
    let dt = crate::presentation::effect_step(state.get(), &session, time.delta_secs());
    for (root, visual, base, visibility, view, mut activity) in &mut roots {
        if !settings.scenery && !activity.aims() {
            activity.drill = Drill::default();
            activity.clear_layers(&mut commands);
            continue;
        }
        // Inherit the parent's fog. Offscreen lots neither fetch new sheets
        // nor pay for frame updates. But a gun's are sent for at once: an
        // emplacement without its gun would be noticed.
        let first = activity.layers.is_empty();
        let mount = first && activity.aims();
        if !view.get() && first && !mount {
            continue;
        }
        let mut active =
            visual.revealed && *visibility != Visibility::Hidden && base.color.alpha() >= 0.999;
        let mut trainees = None;
        if visual.kind == EntityType::Building(BuildingType::Barracks) {
            // Only the owner may see a final step after the queue clears.
            // Fog, leaving the view and ownership changes hide it at once.
            let order = if active && view.get() {
                world
                    .entities
                    .binary_search_by_key(&visual.sim_id, |e| e.id)
                    .map_or(Order::Hidden, |i| {
                        let lot = &world.entities[i];
                        training(
                            lot.owner,
                            selection.active_player,
                            lot.production_queue.as_ref(),
                        )
                    })
            } else {
                Order::Hidden
            };
            let layer = activity.layers.first().copied();
            trainees = activity.drill.sample(tick, visual.sim_id.0, order, || {
                layer
                    .and_then(|child| layers.get(child).ok())
                    .is_some_and(|(sprite, _)| server.is_loaded(sprite.image.id()))
            });
            active = trainees.is_some();
        }
        if !active && !mount {
            for &child in &activity.layers {
                if let Ok((_, mut shown)) = layers.get_mut(child) {
                    shown.set_if_neq(Visibility::Hidden);
                }
            }
            continue;
        }
        if !view.get() && !mount {
            continue;
        }
        let tint = trainees.map_or(base.color, |pose| {
            base.color.with_alpha(base.color.alpha() * pose.alpha)
        });
        let clips = activity.clips;
        if activity.aims() && dt > 0. {
            if let Some(way) = aim(world, visual.sim_id) {
                activity.heading = turned(activity.heading, way, TURNS * dt);
            }
        }
        let owner = || {
            let index = world
                .entities
                .binary_search_by_key(&visual.sim_id, |e| e.id);
            index.ok().and_then(|index| world.entities[index].owner)
        };
        let insets = clips.iter().flat_map(|clip| {
            let aims = clip.team.is_some();
            let colours = clip.team.as_deref().map(|team| (team, aims, true));
            std::iter::once((clip, aims, false)).chain(colours)
        });
        for (index, (clip, aims, colours)) in insets.enumerate() {
            let seed = visual
                .sim_id
                .0
                .wrapping_mul(37)
                .wrapping_add(index as u64 * 19);
            let rect = Some(if let Some(pose) = trainees {
                clip.cell_rect(pose.frame)
            } else if aims {
                clip.toward(activity.heading)
            } else {
                clip.rect(tick, seed)
            });
            if let Some(&child) = activity.layers.get(index) {
                if let Ok((mut sprite, mut shown)) = layers.get_mut(child) {
                    shown.set_if_neq(Visibility::Inherited);
                    // An inset includes part of the surrounding walls or
                    // paving. Keep it as sooty as its parent, even on repair.
                    if !colours && sprite.color != tint {
                        sprite.color = tint;
                    }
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
            // Between the base and team trim, below the lighting pass. A
            // gun, with trim of its own, is over the building's.
            let z = match (aims, colours) {
                (false, _) => 0.000005,
                (true, false) => 0.000012,
                (true, true) => 0.000014,
            };
            let tint = if colours { team_tint(owner()) } else { tint };
            let mut child = commands.spawn((
                Sprite {
                    image,
                    rect,
                    color: tint,
                    custom_size: Some(Vec2::from(clip.size)),
                    ..default()
                },
                Transform::from_xyz(x, y, z),
                if active {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
                ChildOf(root),
            ));
            if colours {
                child.insert(Colours);
            }
            if aims {
                child.insert(GunLayer);
            }
            let child = child.id();
            activity.layers.push(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntitySnapshot, QueueItem, UnitType};

    #[test]
    fn insets_follow_the_parent_fog_clock_and_scenery_setting() {
        use shared::{EntityId, WorldSnapshot};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Settings>()
            .init_resource::<SelectionState>()
            .insert_resource(State::new(GameState::InGame))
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
        let soot = Color::srgb(0.72, 0.64, 0.60);
        app.world_mut().get_mut::<Sprite>(root).unwrap().color = soot;
        app.update();
        let child = app.world().get::<Activity>(root).unwrap().layers[0];
        assert_eq!(app.world().get::<Sprite>(child).unwrap().color, soot);
        let pose = |app: &App| app.world().get::<Sprite>(child).unwrap().rect.unwrap();
        let first = pose(&app);
        app.world_mut().get_mut::<Sprite>(root).unwrap().color = Color::WHITE;
        app.update();
        assert_eq!(
            app.world().get::<Sprite>(child).unwrap().color,
            Color::WHITE
        );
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
    fn a_gun_is_mounted_when_its_emplacement_is_done_and_turns_to_its_target() {
        use crate::input::sorties::tests::{airfield, squadron};
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_resource::<Settings>()
            .init_resource::<SelectionState>()
            .insert_resource(State::new(GameState::InGame))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ))
            .insert_non_send(SimSession::default())
            .add_systems(Update, animate);
        let mut gun = airfield(1, 0.);
        gun.entity_type = EntityType::Building(BuildingType::AntiAirGun);
        let mut plane = squadron(2, 2, shared::AirPhase::Raiding);
        // Behind it as it rests, by its left.
        plane.position = [-10., 0., 6.];
        let world = app.world_mut();
        // It isn't scenery.
        world.resource_mut::<Settings>().scenery = false;
        let image = world
            .resource::<AssetServer>()
            .load("sprites/buildings/anti_air_gun_pit_base.png");
        let mut sprite = Sprite::from_image(image);
        sprite.color.set_alpha(0.5);
        let activity = Activity::for_sprite(&sprite).unwrap();
        let root = world
            .spawn((
                sprite,
                activity,
                ViewVisibility::VISIBLE,
                SimVisual {
                    sim_id: gun.id,
                    kind: gun.entity_type,
                    revealed: true,
                    pick: Rect::default(),
                    occludes: true,
                },
            ))
            .id();
        let show = |app: &mut App, gun: &EntitySnapshot| {
            let mut now = WorldSnapshot::new(1);
            now.entities = vec![gun.clone(), plane.clone()];
            app.world_mut().non_send_mut::<SimSession>().current = Some(now);
            app.update();
            let activity = app.world().get::<Activity>(root).unwrap();
            assert_eq!(activity.layers.len(), 2, "itself and its owner's colours");
            let look = |layer: Entity| {
                assert!(app.world().get::<GunLayer>(layer).is_some());
                let shown = app.world().get::<Visibility>(layer).unwrap();
                let sprite = app.world().get::<Sprite>(layer).unwrap();
                (*shown != Visibility::Hidden, sprite.rect.unwrap())
            };
            let [body, colours] = [0, 1].map(|layer| look(activity.layers[layer]));
            let clip = &catalog()["anti_air_gun_pit"][0];
            let team = clip.team.as_ref().unwrap();
            assert_eq!(body.1, clip.toward(activity.heading()));
            assert_eq!(colours, (body.0, team.toward(activity.heading())));
            (body.0, body.1, activity.heading())
        };
        // Not while it is being built.
        let (shown, at_rest, _) = show(&mut app, &gun);
        assert!(!shown);
        app.world_mut()
            .get_mut::<Sprite>(root)
            .unwrap()
            .color
            .set_alpha(1.0);
        assert_eq!(show(&mut app, &gun), (true, at_rest, AT_REST));
        gun.combat = Some(shared::CombatState {
            target: EntityId(2),
            in_range: true,
            strikes: 0,
        });
        // It takes a moment, and then stays on it.
        let (_, _, first) = show(&mut app, &gun);
        assert!(first != AT_REST && (first - AT_REST).abs() < TURNS * 0.06);
        for _ in 0..30 {
            show(&mut app, &gun);
        }
        let (_, on_it, heading) = show(&mut app, &gun);
        assert!((heading - 6_f32.atan2(-10.)).abs() < 1e-3, "{heading}");
        assert_ne!(on_it, at_rest);
        // It is left pointing there.
        gun.combat = None;
        assert_eq!(show(&mut app, &gun), (true, on_it, heading));
    }

    #[test]
    fn only_local_training_at_the_head_of_the_queue_is_visible() {
        let owner = PlayerId(1);
        let mut queue = ProductionQueueState {
            items: vec![],
            rally: None,
        };
        assert_eq!(training(Some(owner), owner, None), Order::Dismiss);
        assert_eq!(training(Some(owner), owner, Some(&queue)), Order::Dismiss);
        let item = |kind| QueueItem {
            kind,
            ticks_remaining: 10,
            total_ticks: 50,
        };
        queue.items.push(item(QueueKind::Unit(UnitType::Infantry)));
        assert_eq!(training(Some(owner), owner, Some(&queue)), Order::Train);
        assert_eq!(
            training(Some(owner), PlayerId(2), Some(&queue)),
            Order::Hidden
        );
        assert_eq!(training(None, owner, Some(&queue)), Order::Hidden);
        queue
            .items
            .insert(0, item(QueueKind::Research("drill".into())));
        assert_eq!(training(Some(owner), owner, Some(&queue)), Order::Dismiss);
    }

    #[test]
    fn a_gun_turns_the_shorter_way_to_what_it_shoots_at() {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(turned(0.1, 0.3, 1.0), 0.3));
        assert!(near(turned(0.1, 3.0, 0.5), 0.6));
        assert!(near(turned(0.1, -0.3, 1.0), TAU - 0.3));
        assert!(near(turned(6.2, 0.2, 0.1), 6.3 - TAU));
        // The target is a snapshot's, by its place on the ground.
        let mut gun = crate::input::sorties::tests::airfield(1, 10.);
        let mut plane = crate::input::sorties::tests::squadron(2, 1, shared::AirPhase::Raiding);
        plane.position = [10., 0., 7.];
        gun.combat = Some(shared::CombatState {
            target: plane.id,
            in_range: true,
            strikes: 1,
        });
        let mut world = WorldSnapshot::new(1);
        world.entities = vec![gun.clone(), plane];
        assert!(near(aim(&world, gun.id).unwrap(), PI / 2.0));
        world.entities[0].combat = None;
        assert_eq!(aim(&world, gun.id), None);
    }

    #[test]
    fn a_guns_cells_are_headings_from_the_right_round_to_the_left() {
        for name in ["anti_air_gun_pit", "anti_air_gun_pit_modern"] {
            let clip = &catalog()[name][0];
            let team = clip.team.as_ref().expect("its owner's colours");
            assert_eq!(team.image, format!("{name}_team"));
            assert_eq!(team.frames, clip.frames);
            assert_eq!(clip.toward(0.0), clip.cell_rect(0));
            assert_eq!(clip.toward(TAU - 0.01), clip.cell_rect(0));
            let step = TAU / clip.frames as f32;
            assert_eq!(clip.toward(step * 5.4), clip.cell_rect(5));
        }
    }

    #[test]
    fn animation_cells_loop_without_spilling_into_the_gutter() {
        for (name, clips) in catalog() {
            assert!(!clips.is_empty(), "{name}");
            // A pose each tick, with the original loop lengths.
            let cycle = [
                ("barracks", drill::FRAMES),
                ("farm_pigs", 48),
                ("market", 112),
                ("stable", 144),
            ]
            .into_iter()
            .find_map(|(kind, ticks)| name.starts_with(kind).then_some(ticks));
            if let Some(ticks) = cycle {
                assert_eq!(clips.len(), 1);
                assert_eq!(clips[0].frames, ticks, "{name}");
                assert_eq!(clips[0].ticks, ticks, "{name}");
            }
            for clip in clips {
                assert!(clip.columns > 0 && clip.frames > 1);
                assert_eq!(clip.frames, clip.ticks, "{name} {}", clip.image);
                match clip.image.as_str() {
                    "airfield" | "airfield_modern" | "plume" => assert_eq!(clip.ticks, 80),
                    "airfield_modern_aerial" => assert_eq!(clip.ticks, 96),
                    _ => {}
                }
                let first = clip.rect(0, 0);
                assert_eq!(first.min, Vec2::splat(2.));
                assert_eq!(first, clip.rect(clip.ticks.into(), 0));
                assert_eq!(clip.rect(7, 37), clip.rect(44, 0));
                let mut cells = Vec::new();
                for t in 0..u64::from(clip.ticks) {
                    let rect = clip.rect(t, 0);
                    assert!(!cells.contains(&rect), "{name} {} tick {t}", clip.image);
                    cells.push(rect);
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
                for clip in std::iter::once(clip).chain(clip.team.as_deref()) {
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
        }
        for era in ["", "_ancient"] {
            for culture in ["", "_asian", "_mediterranean"] {
                for kind in [
                    "stable",
                    "lumber_mill",
                    "barracks",
                    "smelter",
                    "market",
                    "farm_pigs",
                ] {
                    assert!(catalog().contains_key(&format!("{kind}{culture}{era}")));
                }
            }
        }
        for era in ["industrial", "modern"] {
            for culture in ["", "_asian", "_mediterranean"] {
                let market = format!("market{culture}_{era}");
                assert_eq!(catalog()[&market][0].image, market);
            }
            for kind in ["barracks", "smelter", "farm_pigs"] {
                assert!(catalog().contains_key(&format!("{kind}_{era}")));
            }
        }
        assert!(catalog().contains_key("stable_industrial"));
        // The windsocks, the Modern tower's aerial, and the guns.
        for (name, clips) in [
            ("airfield", 1),
            ("airfield_modern", 2),
            ("anti_air_gun_pit", 1),
            ("anti_air_gun_pit_modern", 1),
        ] {
            assert_eq!(catalog()[name].len(), clips, "{name}");
        }
    }
}
