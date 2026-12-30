//! The same snapshot always places the same masonry and timber, including
//! when seeking through a replay. Each image owns its own crop and anchor.

use super::{Scaffold, SelectionRing, SimSession, SimVisual};
use crate::render::ArtAssets;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

#[derive(Default, Clone, Copy)]
pub(super) struct Site([Option<Entity>; 3]);

/// Only an unfinished, revealed building can request worksite art.
/// Keep these separate from the building, since the ground shadow pass
/// uses a world-space transform and each stage has a different height.
#[derive(SystemParam)]
pub(crate) struct Worksites<'w, 's> {
    images: Res<'w, Assets<Image>>,
    layers: Query<
        'w,
        's,
        (&'static mut Sprite, &'static mut Transform),
        (With<Scaffold>, Without<SimVisual>, Without<SelectionRing>),
    >,
}

#[derive(Clone, Copy)]
struct Pose {
    building: f32,
    layers: [f32; 3],
}

/// Interpolate only between two observations of the same worksite. A
/// completed building, a wall and a seek use the snapshot immediately.
pub(crate) fn interpolated(session: &SimSession, entity: &shared::EntitySnapshot) -> Option<f32> {
    let p = entity.construction?;
    let previous = session
        .previous
        .as_ref()
        .filter(|s| s.tick < session.tick());
    let Some(world) = previous
        .filter(|_| !matches!(entity.entity_type, shared::EntityType::Building(b) if b.is_wall()))
    else {
        return Some(p);
    };
    let old = world
        .entities
        .binary_search_by_key(&entity.id, |e| e.id)
        .ok()
        .map(|i| &world.entities[i])
        .filter(|e| e.entity_type == entity.entity_type && e.owner == entity.owner)
        .and_then(|e| e.construction);
    Some(old.map_or(p, |a| a.lerp(p, session.alpha.clamp(0., 1.))))
}

pub(super) fn ease(p: f32, from: f32, to: f32) -> f32 {
    let t = ((p - from) / (to - from)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Pose {
    fn field(progress: f32) -> Self {
        // A low, pegged-out lot gives way to the field and its fence.
        // The final third belongs to the pen and livestock (crops.rs).
        Self {
            building: 0.998 * ease(progress, 0.04, 0.64),
            layers: [1. - ease(progress, 0.24, 0.69), 0., 0.],
        }
    }

    fn at(progress: f32) -> Self {
        // At each handoff raise the new frame before taking the old
        // timbers away, keeping the shared footings solid.
        let frame = ease(progress, 0.14, 0.25);
        let high = ease(progress, 0.44, 0.55);
        Self {
            // Only a completed building may receive lamps or activity.
            building: 0.998 * ease(progress, 0.12, 1.),
            layers: [
                1. - ease(progress, 0.25, 0.36),
                frame * (1. - ease(progress, 0.55, 0.65)),
                high * (1. - ease(progress, 0.72, 1.)),
            ],
        }
    }
}

impl Site {
    pub(super) fn entities(self) -> impl Iterator<Item = Entity> {
        self.0.into_iter().flatten()
    }
}

impl Worksites<'_, '_> {
    /// Draw a visible worksite, or retire its layers if it disappeared.
    /// The caller retries pending layers even when progress is stationary.
    pub(super) fn draw(
        &mut self,
        commands: &mut Commands,
        site: &mut Site,
        position: Vec3,
        visible: Option<(f32, u32, &ArtAssets, bool)>,
    ) -> (f32, bool) {
        let Some((progress, tiles, art, field)) = visible else {
            for id in std::mem::take(site).entities() {
                commands.entity(id).despawn();
            }
            return (1., false);
        };
        let mut pose = if field {
            Pose::field(progress)
        } else {
            Pose::at(progress)
        };
        let mut waiting = false;
        let mut previous = None;
        let mut ready = [None; 3];
        for (i, weight) in pose.layers.iter().enumerate() {
            // Give the next stage a head start. A late join goes straight
            // to the current layer without requesting obsolete ones.
            let ahead = !field
                && ((i == 1 && (0.04..=0.14).contains(&progress))
                    || (i == 2 && (0.34..=0.44).contains(&progress)));
            let Some(look) = art.scaffold(tiles, i, *weight > 0. || ahead) else {
                waiting |= *weight > 0.;
                continue;
            };
            if self.images.contains(look.layers.base.id()) {
                ready[i] = Some(look);
                if site.0[i].is_some() {
                    previous = Some(i);
                }
            } else if *weight > 0. {
                waiting = true;
            }
        }
        if waiting {
            // Stay solid if the new layer is still on the wire. A jump
            // across several stages may leave just the old one available.
            if let Some(i) = (0..3)
                .find(|&i| ready[i].is_some() && pose.layers[i] > 0.)
                .or(previous)
            {
                // Even an older frame should fade on schedule if the
                // building is nearly complete before the download ends.
                let opacity = pose.layers.into_iter().fold(0., f32::max);
                pose.layers = [0.; 3];
                pose.layers[i] = opacity;
            } else {
                // The first request hasn't arrived yet. Keep the location
                // identifiable without turning the future building solid.
                pose.building = pose.building.max(0.16);
            }
        }

        for (i, slot) in site.0.iter_mut().enumerate() {
            let alpha = pose.layers[i];
            let Some(look) = ready[i].filter(|_| alpha > 0.) else {
                if let Some(id) = slot.take() {
                    commands.entity(id).despawn();
                }
                continue;
            };
            let at = position + Vec3::Z * (0.0005 + i as f32 * 0.00002);
            if let Some(id) = *slot {
                if let Ok((mut sprite, mut transform)) = self.layers.get_mut(id) {
                    if sprite.color.alpha() != alpha {
                        sprite.color.set_alpha(alpha);
                    }
                    if transform.translation != at {
                        transform.translation = at;
                    }
                }
            } else {
                *slot = Some(
                    commands
                        .spawn((
                            Scaffold,
                            Sprite {
                                image: look.layers.base.clone(),
                                custom_size: Some(look.size),
                                color: Color::WHITE.with_alpha(alpha),
                                ..default()
                            },
                            look.anchor,
                            Transform::from_translation(at),
                        ))
                        .id(),
                );
            }
        }
        (pose.building, waiting)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        crops::FarmStages,
        fog::FogOfWar,
        game_state::{GameState, PlayerCultures},
        input::{InputState, SelectionState},
        overlays::{sync_team_layers, TeamLayer},
        presentation::{fade_the_dead, sync_presentation, VisualMap},
        render::{curved_walls::CurvedWallNetwork, load_art_assets, ShownBars},
        session::{SimSession, DEFAULT_SEED, DEFAULT_TICK_RATE},
        settings::Settings,
    };
    use bevy::sprite::Anchor;
    use shared::{BuildingType, Culture, EntityType, PlayerId};

    #[test]
    fn the_frame_rises_before_the_footings_disappear() {
        assert_eq!(Pose::at(0.).building, 0.);
        assert_eq!(Pose::at(0.1).layers, [1., 0., 0.]);
        assert_eq!(Pose::at(0.25).layers, [1., 1., 0.]);
        assert_eq!(Pose::at(0.4).layers, [0., 1., 0.]);
        assert_eq!(Pose::at(0.55).layers, [0., 1., 1.]);
        assert_eq!(Pose::at(0.65).layers, [0., 0., 1.]);
        assert!(Pose::at(0.90).layers[2] < 0.5);
        assert!(Pose::at(0.90).building > 0.9);
        assert_eq!(Pose::at(1.).layers, [0.; 3]);
        for step in 1..=1000 {
            let p = step as f32 / 1000.;
            let pose = Pose::at(p);
            assert!(pose.building >= Pose::at(p - 0.001).building);
            assert!(pose.building < 0.999);
            assert!(pose.building > 0.7 || pose.layers.contains(&1.));
        }
    }

    #[test]
    fn a_site_tracks_visibility_downloads_replay_jumps_and_cancellation() {
        // Drive presentation without an ImagePlugin. Install decoded images
        // ourselves to simulate downloads ending in the middle of a pause.
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Startup, load_art_assets);
        app.update();
        let world = app.world_mut();
        let mut session = SimSession::default();
        session.start_skirmish(
            DEFAULT_TICK_RATE,
            DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let snapshot = session.current.as_mut().unwrap();
        let mut city = snapshot
            .entities
            .iter()
            .find(|e| e.entity_type == EntityType::Building(BuildingType::TownCenter))
            .unwrap()
            .clone();
        city.owner = Some(PlayerId(1));
        let id = city.id;
        snapshot.entities = vec![city];
        world.insert_non_send(session);
        world.init_resource::<VisualMap>();
        world.init_resource::<ShownBars>();
        world.init_resource::<FarmStages>();
        world.init_resource::<SelectionState>();
        world.init_resource::<PlayerCultures>();
        world.init_resource::<InputState>();
        world.init_resource::<Settings>();
        world.init_resource::<CurvedWallNetwork>();
        world.insert_resource(State::new(GameState::Paused));
        world.insert_resource(FogOfWar::new(4, Handle::default(), Handle::default()));
        let server = world.resource::<AssetServer>().clone();
        world.resource_mut::<ArtAssets>().load_looks(
            &[(Culture::European, 1)],
            &[1],
            crate::render::StartArt::All,
            &server,
            &mut Assets::default(),
        );
        let mut schedule = Schedule::default();
        schedule.add_systems((sync_presentation, sync_team_layers, fade_the_dead).chain());
        let mut show = |world: &mut World, progress| {
            world
                .non_send_mut::<SimSession>()
                .current
                .as_mut()
                .unwrap()
                .entities[0]
                .construction = progress;
            schedule.run(world);
            world.resource::<VisualMap>().entities[&id]
        };
        let arrive = |world: &mut World, stage| {
            let sprite = world
                .resource::<ArtAssets>()
                .scaffold(5, stage, false)
                .expect("requested");
            let handle = sprite.layers.base.id();
            world
                .resource_mut::<Assets<Image>>()
                .insert(handle, Image::default())
                .unwrap();
            handle
        };

        let city = show(world, None);
        assert_eq!(city.site.entities().count(), 0);
        let root = city.root;
        let select = world.get::<SimVisual>(root).unwrap().pick;
        // Entirely hidden construction never fetches a layer.
        world.resource_mut::<SelectionState>().active_player = PlayerId(2);
        assert_eq!(show(world, Some(0.1)).site.entities().count(), 0);
        assert_eq!(world.get::<Visibility>(root), Some(&Visibility::Hidden));
        for i in 0..3 {
            assert!(world
                .resource::<ArtAssets>()
                .scaffold(5, i, false)
                .is_none());
        }

        world.resource_mut::<SelectionState>().active_player = PlayerId(1);
        show(world, Some(0.1));
        let foundation = arrive(world, 0);
        let first = show(world, Some(0.1)).site.0[0].unwrap();
        assert_eq!(world.get::<Sprite>(first).unwrap().image.id(), foundation);
        assert!(!world.get::<SimVisual>(root).unwrap().occludes);
        // The old image stays up until the new one is available.
        assert_eq!(show(world, Some(0.40)).site.0[0], Some(first));
        let frame = arrive(world, 1);
        let second = show(world, Some(0.40)).site.0[1].unwrap();
        assert!(world.get_entity(first).is_err());
        let drawn = world.get::<Sprite>(second).unwrap();
        let art = world.resource::<ArtAssets>().scaffold(5, 1, false).unwrap();
        assert_eq!(drawn.image.id(), frame);
        assert_eq!(drawn.custom_size, Some(art.size));
        assert_eq!(world.get::<Anchor>(second), Some(&art.anchor));
        // Jump into the final fade before the high scaffold has arrived.
        assert_eq!(show(world, Some(0.90)).site.0[1], Some(second));
        assert_eq!(
            world.get::<Sprite>(second).unwrap().color.alpha(),
            Pose::at(0.9).layers[2]
        );
        arrive(world, 2);
        assert_eq!(show(world, Some(0.55)).site.entities().count(), 2);
        let third = show(world, Some(0.90)).site.0[2].unwrap();
        assert!(world.get::<Sprite>(third).unwrap().color.alpha() < 0.5);
        assert_eq!(show(world, None).site.entities().count(), 0);
        assert!(world.get_entity(third).is_err());
        assert_eq!(world.get::<Sprite>(root).unwrap().color.alpha(), 1.);
        assert_eq!(world.get::<SimVisual>(root).unwrap().pick, select);
        assert!(world.get::<SimVisual>(root).unwrap().occludes);
        // Seek back, obscure, reveal and cancel the same city.
        let back = show(world, Some(0.65)).site.0[2].unwrap();
        world.resource_mut::<SelectionState>().active_player = PlayerId(2);
        show(world, Some(0.65));
        assert!(world.get_entity(back).is_err());
        // An ownership redraw under fog should stay hidden on the very
        // first frame, even if all three stages are resident.
        world.resource_mut::<SelectionState>().active_player = PlayerId(1);
        world
            .non_send_mut::<SimSession>()
            .current
            .as_mut()
            .unwrap()
            .entities[0]
            .owner = Some(PlayerId(2));
        let hidden = show(world, Some(0.4));
        assert!(world.get_entity(root).is_err());
        let root = hidden.root;
        assert!(!world.get::<SimVisual>(root).unwrap().revealed);
        assert_eq!(hidden.site.entities().count(), 0);
        world.resource_mut::<SelectionState>().active_player = PlayerId(2);
        let cancelled = show(world, Some(0.4)).site.0[1].unwrap();
        let body_alpha = world.get::<Sprite>(root).unwrap().color.alpha();
        let team = world
            .query_filtered::<&Sprite, With<TeamLayer>>()
            .single(world)
            .unwrap();
        assert_eq!(body_alpha, team.color.alpha());
        world
            .non_send_mut::<SimSession>()
            .current
            .as_mut()
            .unwrap()
            .entities
            .clear();
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        schedule.run(world);
        assert!(world.get::<Sprite>(root).unwrap().color.alpha() < body_alpha);
        assert!(world.get::<Sprite>(cancelled).unwrap().color.alpha() < 1.);
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(1));
        schedule.run(world);
        assert!(world.get_entity(root).is_err());
        assert!(world.get_entity(cancelled).is_err());
    }
}
