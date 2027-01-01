//! Which unit sheets on their way are wanted first, by what the player can
//! see (`render::sheets`).
use std::collections::HashSet;

use bevy::prelude::*;
use shared::UnitType;

use super::{CitizenVisual, SimVisual};
use crate::aircraft::{Apron, Squadron};
use crate::camera::MainCamera;
use crate::overlays::{camera_view, Silhouette};
use crate::render::{ArtAssets, CitizenAnim, Drawn, MatchArtLoading};

/// About how far a unit reaches from its ground point, in world px.
const REACH: f32 = 96.0;
/// The same of a squadron in the air, and of an airfield's apron.
const WIDE: f32 = 220.0;

/// Put the sheets on their way in order ([`ArtAssets::rank_sheets`]), and
/// have a match that is opening wait for the ones in view.
pub(super) fn rank_sheets(
    art: Option<ResMut<ArtAssets>>,
    loading: Res<MatchArtLoading>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    units: Query<(Entity, &SimVisual, &Transform, &CitizenVisual)>,
    (squadrons, aprons): (
        Query<(&SimVisual, &Transform, &Squadron)>,
        Query<(&SimVisual, &Transform, &Apron)>,
    ),
    silhouettes: Query<(&Silhouette, &Visibility)>,
) {
    let opening = loading.opening();
    let Some(mut art) = art.filter(|art| art.ranks_sheets(opening)) else {
        return;
    };
    let view = camera_view(&camera, REACH);
    let behind: HashSet<Entity> = silhouettes
        .iter()
        .filter(|(_, visibility)| **visibility != Visibility::Hidden)
        .map(|(silhouette, _)| silhouette.unit)
        .collect();
    let mut drawn = HashSet::new();
    for (root, visual, transform, unit) in &units {
        if !visual.revealed {
            continue;
        }
        let at = transform.translation.truncate();
        let now = Drawn {
            kind: unit.kind,
            culture: unit.culture,
            look: unit.look,
            anim: unit.anim,
            in_view: view.is_none_or(|view| view.contains(at)),
            behind: behind.contains(&root),
            stands_in: false,
        };
        drawn.insert(now);
        // Ask for the tool while the worker finishes the approach. A late
        // sheet mustn't wait for the last idle pose to start loading.
        if let Some(anim) = unit.work_entry.job() {
            drawn.insert(Drawn { anim, ..now });
        }
        if let Some(look) = unit.next_look {
            drawn.insert(Drawn {
                look,
                stands_in: true,
                ..now
            });
        }
    }
    // Aircraft over the land, and those that stand at home.
    let sky = camera_view(&camera, WIDE);
    let mut plane = |visual: &SimVisual, transform: &Transform, (culture, era), anim| {
        if visual.revealed {
            let at = transform.translation.truncate();
            drawn.insert(Drawn {
                kind: UnitType::Squadron,
                culture,
                look: crate::session::UnitLook::Era(era),
                anim,
                in_view: sky.is_none_or(|view| view.contains(at)),
                behind: false,
                stands_in: false,
            });
        }
    };
    for (visual, transform, squadron) in &squadrons {
        plane(visual, transform, squadron.look, squadron.anim());
    }
    for (visual, transform, apron) in &aprons {
        for look in apron.looks.into_iter().flatten() {
            plane(visual, transform, look, CitizenAnim::Idle);
        }
    }
    // Which sheets come first changes nothing for whoever watches the art.
    art.bypass_change_detection().rank_sheets(&drawn, opening);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crops::FarmStages;
    use crate::game_state::{GameState, PlayerCultures};
    use crate::input::{InputState, SelectionState};
    use crate::overlays::{sync_team_layers, TeamLayer};
    use crate::presentation::{sync_presentation, VisualMap};
    use crate::render::{curved_walls::CurvedWallNetwork, load_art_assets, ShownBars};
    use crate::render::{CitizenAnim, CitizenArt, Layered};
    use crate::session::{SimSession, DEFAULT_SEED, DEFAULT_TICK_RATE};
    use crate::settings::Settings;
    use shared::{AgeId, Culture, EntityId, EntityType, PlayerId, UnitType};

    /// A citizen of Antiquity, whose sheets come when the test says so.
    struct Page {
        app: App,
        citizen: EntityId,
    }

    impl Page {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
                .init_asset::<Image>()
                .init_asset::<TextureAtlasLayout>()
                .init_resource::<VisualMap>()
                .init_resource::<ShownBars>()
                .init_resource::<FarmStages>()
                .init_resource::<SelectionState>()
                .init_resource::<PlayerCultures>()
                .init_resource::<InputState>()
                .init_resource::<Settings>()
                .init_resource::<CurvedWallNetwork>()
                .init_resource::<MatchArtLoading>()
                .insert_resource(State::new(GameState::InGame))
                .add_systems(Startup, load_art_assets);
            app.update();
            let mut session = SimSession::default();
            let setup = shared::SkirmishSetup::default();
            session.start_skirmish(DEFAULT_TICK_RATE, DEFAULT_SEED, &setup);
            let snapshot = session.current.as_mut().unwrap();
            let is_citizen = EntityType::Unit(UnitType::Citizen);
            snapshot
                .entities
                .retain(|e| e.entity_type == is_citizen && e.owner == Some(PlayerId(1)));
            snapshot.entities.truncate(1);
            let citizen = snapshot.entities[0].id;
            let world = app.world_mut();
            world.insert_non_send(session);
            app.add_systems(
                Update,
                (sync_presentation, sync_team_layers, rank_sheets).chain(),
            );
            let mut page = Self { app, citizen };
            page.load(&[1]);
            page
        }

        /// The looks of these eras and no others.
        fn load(&mut self, eras: &[u8]) {
            let world = self.app.world_mut();
            let server = world.resource::<AssetServer>().clone();
            world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
                let pairs: Vec<_> = eras.iter().map(|&era| (Culture::European, era)).collect();
                let mut art = world.resource_mut::<ArtAssets>();
                art.load_looks(
                    &pairs,
                    eras,
                    crate::render::StartArt::All,
                    &server,
                    &mut layouts,
                );
            });
        }

        fn look(&self, era: u8) -> &CitizenArt {
            let art = self.app.world().resource::<ArtAssets>();
            art.unit(UnitType::Citizen, Culture::European, era).unwrap()
        }

        fn clip(&self, era: u8, anim: CitizenAnim) -> Layered {
            self.look(era).anim(anim).layers.clone()
        }

        fn arrive(&mut self, layers: &Layered) {
            self.app
                .world_mut()
                .resource_mut::<ArtAssets>()
                .arrive(layers);
        }

        fn reach_the_middle_ages(&mut self) {
            let mut session = self.app.world_mut().non_send_mut::<SimSession>();
            let session = &mut *session;
            let snapshot = session.current.as_mut().unwrap();
            for player in &mut snapshot.players {
                player.current_age = AgeId::new("medieval_age");
            }
            session.info.as_mut().unwrap().observe(snapshot);
        }

        /// The images of its body and its team colours, a frame later.
        fn drawn(&mut self) -> (AssetId<Image>, AssetId<Image>) {
            self.app.update();
            let world = self.app.world_mut();
            let root = world.resource::<VisualMap>().root(self.citizen).unwrap();
            let body = world.get::<Sprite>(root).unwrap().image.id();
            let mut layers = world.query_filtered::<(&ChildOf, &Sprite), With<TeamLayer>>();
            let mut team = layers.iter(world).filter(|(of, _)| of.parent() == root);
            (body, team.next().unwrap().1.image.id())
        }
    }

    #[test]
    fn planes_overhead_and_at_home_are_drawn_from_the_sheets_that_come_first() {
        use crate::aircraft::{make_planes, park};
        use crate::input::sorties::tests::{airfield, squadron};
        use crate::render::Need;
        use shared::AirPhase::{Covering, Ready};
        let mut page = Page::new();
        page.app.add_systems(
            Update,
            (make_planes, park)
                .chain()
                .after(sync_presentation)
                .before(rank_sheets),
        );
        let world = page.app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
            let need = Need::Unit(UnitType::Squadron, Culture::European, 3.into());
            let mut art = world.resource_mut::<ArtAssets>();
            art.load_now(&[need].into(), &server, &mut layouts);
        });
        let mut first = |flights: Vec<shared::EntitySnapshot>| {
            let mut session = page.app.world_mut().non_send_mut::<SimSession>();
            let snapshot = session.current.as_mut().unwrap();
            // Another world is a later one: who is at home is looked up once
            // a tick.
            snapshot.tick += 1;
            snapshot.entities = [airfield(1, 0.)].into_iter().chain(flights).collect();
            for _ in 0..2 {
                page.app.update();
            }
            let art = page.app.world().resource::<ArtAssets>();
            let planes = art.unit(UnitType::Squadron, Culture::European, 3).unwrap();
            [CitizenAnim::Fly, CitizenAnim::Idle, CitizenAnim::Spin]
                .map(|anim| art.wanted_now(&planes.anim(anim).layers))
        };
        assert_eq!(first(vec![]), [false; 3]);
        assert_eq!(first(vec![squadron(2, 1, Ready)]), [false, true, false]);
        let mut away = squadron(3, 1, Covering);
        away.position = [30., 0., 0.];
        assert_eq!(first(vec![away]), [true, false, false]);
    }

    fn images(layers: &Layered) -> (AssetId<Image>, AssetId<Image>) {
        (layers.base.id(), layers.team.as_ref().unwrap().id())
    }

    #[test]
    fn replay_holds_the_soldier_and_the_fall_then_clears_the_old_picture() {
        use crate::presentation::{casualties, destruction, fade_the_dead, Fading};
        use crate::render::Need;
        use std::time::Duration;

        let mut page = Page::new();
        page.app
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_millis(50),
            ))
            .init_resource::<destruction::DamageArt>()
            .add_systems(
                Update,
                (casualties::animate, fade_the_dead)
                    .chain()
                    .after(sync_team_layers),
            );
        let world = page.app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let kind = UnitType::Archer;
        let frames = world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
            let mut art = world.resource_mut::<ArtAssets>();
            let need = Need::Unit(kind, Culture::European, 1.into());
            art.load_now(&[need].into(), &server, &mut layouts);
            let look = art.unit(kind, Culture::European, 1).unwrap();
            let idle = look.anim(CitizenAnim::Idle).layers.clone();
            let fall = look.fall.as_ref().unwrap().layers.clone();
            let frames = look.fall.as_ref().unwrap().frames;
            art.arrive(&idle);
            art.arrive(&fall);
            frames
        });
        let mut session = world.non_send_mut::<SimSession>();
        session.watching = crate::replay::tests::short_replay().watching;
        session.watching.as_mut().unwrap().speed = 2;
        let mut scene = session.current.clone().unwrap();
        let [x, _, z] = scene.entities[0].position;
        scene.entities[0] = crate::dev_capture::scene_piece(
            page.citizen,
            PlayerId(1),
            EntityType::Unit(kind),
            x,
            z,
        );
        session.show(scene.clone(), true);
        drop(session);
        page.app.update();
        let root = page
            .app
            .world()
            .resource::<VisualMap>()
            .root(page.citizen)
            .unwrap();
        let clock = |page: &Page| page.app.world().get::<CitizenVisual>(root).unwrap().clock;
        let advance = |page: &mut Page, paused| {
            page.app
                .world_mut()
                .non_send_mut::<SimSession>()
                .watching
                .as_mut()
                .unwrap()
                .paused = paused;
            page.app.update();
        };
        scene.tick += 1;
        page.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .show(scene.clone(), false);
        let before = clock(&page);
        advance(&mut page, false);
        assert!((clock(&page) - before - 0.1).abs() < 1e-5);
        let held = clock(&page);
        advance(&mut page, true);
        assert_eq!(clock(&page), held);
        scene.tick += 1;
        scene.entities.clear();
        let world = page.app.world_mut();
        world
            .non_send_mut::<SimSession>()
            .show(scene.clone(), false);
        let fade = world.spawn((Sprite::default(), Fading { left: 1. })).id();
        advance(&mut page, false);
        assert!(page.app.world().get::<casualties::Casualty>(root).is_some());
        let frame = |page: &Page| {
            page.app
                .world()
                .get::<Sprite>(root)
                .unwrap()
                .texture_atlas
                .as_ref()
                .unwrap()
                .index
        };
        let first = frame(&page);
        assert_eq!(first % frames, 0);
        advance(&mut page, false);
        let held = frame(&page);
        assert_ne!(first, held);
        advance(&mut page, true);
        assert_eq!(frame(&page), held);
        assert!((page.app.world().get::<Fading>(fade).unwrap().left - 0.8).abs() < 1e-5);
        page.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .show(scene, true);
        advance(&mut page, true);
        assert!(page.app.world().get_entity(root).is_err());
        assert!(page.app.world().get_entity(fade).is_err());
    }

    #[test]
    fn an_engine_uses_its_wreck_when_ready_and_still_smokes_if_it_is_late() {
        use crate::presentation::{casualties, destruction};
        use crate::render::Need;
        for ready in [false, true] {
            let mut page = Page::new();
            page.app
                .init_resource::<destruction::DamageArt>()
                .add_systems(Update, casualties::animate.after(sync_team_layers));
            let world = page.app.world_mut();
            let server = world.resource::<AssetServer>().clone();
            let kind = UnitType::Catapult;
            let (idle, fall) =
                world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
                    let mut art = world.resource_mut::<ArtAssets>();
                    let need = Need::Unit(kind, Culture::European, 1.into());
                    art.load_now(&[need].into(), &server, &mut layouts);
                    let look = art.unit(kind, Culture::European, 1).unwrap();
                    (
                        look.anim(CitizenAnim::Idle).layers.clone(),
                        look.fall.as_ref().unwrap().layers.clone(),
                    )
                });
            page.arrive(&idle);
            if ready {
                page.arrive(&fall);
            }
            let mut session = page.app.world_mut().non_send_mut::<SimSession>();
            let mut snapshot = session.current.clone().unwrap();
            let [x, _, y] = snapshot.entities[0].position;
            snapshot.entities[0] = crate::dev_capture::scene_piece(
                page.citizen,
                PlayerId(1),
                EntityType::Unit(kind),
                x,
                y,
            );
            session.show(snapshot.clone(), true);
            drop(session);
            assert_eq!(page.drawn(), images(&idle));
            let world = page.app.world_mut();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            snapshot.tick += 1;
            snapshot.entities.clear();
            world.non_send_mut::<SimSession>().show(snapshot, false);
            page.app.update();
            let world = page.app.world();
            assert!(world.get::<SimVisual>(root).is_none());
            assert!(world.get::<casualties::Casualty>(root).is_some());
            let expected = if ready { &fall } else { &idle };
            assert_eq!(world.get::<Sprite>(root).unwrap().image, expected.base);
            let children = world.get::<Children>(root).unwrap();
            assert!(children.iter().any(|child| world
                .get::<Sprite>(child)
                .is_some_and(|s| s.rect == Some(destruction::frame(1280, 128, 0)))));
        }
    }

    #[test]
    fn rifleman_falls_from_the_visible_pose_even_when_the_attack_is_still_arriving() {
        use crate::presentation::{casualties, destruction};
        use crate::render::Need;
        use CitizenAnim::{Attack, Idle};
        let mut page = Page::new();
        page.app
            .init_resource::<destruction::DamageArt>()
            .add_systems(Update, casualties::animate.after(sync_team_layers));
        let world = page.app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let kind = UnitType::Archer;
        let (idle, shot, fall) =
            world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
                let mut art = world.resource_mut::<ArtAssets>();
                let need = Need::Unit(kind, Culture::European, 3.into());
                art.load_now(&[need].into(), &server, &mut layouts);
                let look = art.unit(kind, Culture::European, 3).unwrap();
                (
                    look.anim(Idle).layers.clone(),
                    look.anim(Attack).layers.clone(),
                    look.fall.as_ref().unwrap().layers.clone(),
                )
            });
        page.arrive(&idle);
        page.arrive(&fall);
        for ready in [false, true] {
            if ready {
                page.arrive(&shot);
            }
            let mut session = page.app.world_mut().non_send_mut::<SimSession>();
            let mut snapshot = session.current.clone().unwrap();
            let owner = PlayerId(1);
            let mut player = crate::dev_capture::scene_player(owner, "industrial_age");
            player
                .researched_techs
                .extend(["archer_2".into(), "archer_3".into()]);
            snapshot.players = vec![player];
            let [x, _, y] = snapshot.entities[0].position;
            let unit =
                |id| crate::dev_capture::scene_piece(id, owner, EntityType::Unit(kind), x, y);
            let target = EntityId(page.citizen.0 + 1);
            snapshot.entities = vec![unit(page.citizen), unit(target)];
            snapshot.entities[1].position[0] += 1.;
            session.show(snapshot.clone(), true);
            drop(session);
            assert_eq!(page.drawn(), images(&idle));
            snapshot.tick += 1;
            snapshot.entities[0].combat = Some(shared::CombatState {
                target,
                strikes: 1,
                in_range: true,
            });
            page.app
                .world_mut()
                .non_send_mut::<SimSession>()
                .show(snapshot.clone(), false);
            assert_eq!(page.drawn(), images(if ready { &shot } else { &idle }));
            let world = page.app.world_mut();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            let actor = world.get::<CitizenVisual>(root).unwrap();
            assert_eq!(actor.anim, Attack);
            let row = actor.direction;
            snapshot.tick += 1;
            snapshot.entities.remove(0);
            world.non_send_mut::<SimSession>().show(snapshot, false);
            page.app.update();
            let world = page.app.world();
            assert!(world.get::<SimVisual>(root).is_none());
            let body = world.get::<Sprite>(root).unwrap();
            assert_eq!(body.image, fall.base);
            assert_eq!(
                body.texture_atlas.as_ref().unwrap().index,
                row * 22 + if ready { 15 } else { 0 }
            );
        }
    }

    impl Page {
        fn worker(era: u8) -> Self {
            use CitizenAnim::*;
            let mut page = Self::new();
            if era != 1 {
                page.load(&[1, era]);
            }
            for clip in [
                Walk, Idle, Chop, Mine, Sow, Reap, Hammer, Kneel, DrillKneel, Saw,
            ] {
                if page.look(era).has(clip) {
                    page.arrive(&page.clip(era, clip));
                }
            }
            page.drawn();
            let world = page.app.world_mut();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            world.get_mut::<CitizenVisual>(root).unwrap().look = era.into();
            page
        }

        fn feet(&self) -> Vec2 {
            let world = self.app.world();
            let root = world.resource::<VisualMap>().root(self.citizen).unwrap();
            let unit = world.get::<CitizenVisual>(root).unwrap();
            unit.last_grid + unit.stance
        }

        /// Feed the ordinary renderer a southbound approach and a workplace
        /// across the heading seam. Read the actual sprite, including its row.
        fn step(
            &mut self,
            activity: shared::CitizenActivity,
            job: CitizenAnim,
            step: Vec2,
            dt: f32,
            live: bool,
        ) -> (CitizenAnim, usize, usize, bool) {
            use crate::presentation::{animate_citizen, strikes};
            let world = self.app.world_mut();
            let root = world.resource::<VisualMap>().root(self.citizen).unwrap();
            let mut query =
                world.query::<(&mut CitizenVisual, &mut Sprite, &mut bevy::sprite::Anchor)>();
            let mut actor = world
                .non_send::<SimSession>()
                .current
                .as_ref()
                .unwrap()
                .entities[0]
                .clone();
            world.resource_scope(|world, art: Mut<ArtAssets>| {
                let (mut unit, mut sprite, anchor) = query.get_mut(world, root).unwrap();
                let at = unit.last_grid + step;
                let site = actor.id.0 + 100 + u64::from(job == CitizenAnim::Hammer);
                actor.citizen = Some(shared::CitizenState {
                    activity,
                    building: Some(EntityId(site)),
                    facing: Some((at + Vec2::ONE).to_array()),
                });
                let view = strikes::View {
                    session: &SimSession {
                        previous: Some(shared::WorldSnapshot::new(0)),
                        ..default()
                    },
                    current: &shared::WorldSnapshot::new(1),
                    fog: None,
                    viewer: PlayerId(1),
                };
                let impact = animate_citizen(
                    &mut unit,
                    (sprite.reborrow(), anchor),
                    &art,
                    &actor,
                    (at, false, None, &view, live),
                    job,
                    None,
                    dt,
                );
                let sheet = unit.sheet(&art).unwrap();
                assert_eq!(sprite.image, sheet.layers.base);
                let cell = sprite.texture_atlas.as_ref().unwrap().index;
                (
                    unit.anim,
                    cell / sheet.frames,
                    cell % sheet.frames,
                    impact.is_some(),
                )
            })
        }
    }

    #[test]
    fn the_last_stride_lands_before_turning_and_lifting_the_axe() {
        use shared::CitizenActivity::{ToWork, Working};
        use CitizenAnim::{Chop, Idle, Walk};
        for fps in [30, 60, 120] {
            let mut page = Page::worker(1);
            let dt = 1. / fps as f32;
            let step = -Vec2::Y * 2.625 * dt;
            for _ in 0..fps / 5 {
                assert_eq!(page.step(ToWork, Chop, step, dt, true).0, Walk);
            }
            // The new task arrives while the last grid step is interpolating.
            let mut foot = page.step(Working, Chop, step, dt, true);
            assert_eq!((foot.0, foot.1), (Walk, 12));
            let mut turns = Vec::new();
            for _ in 0..fps {
                let pose = page.step(Working, Chop, Vec2::ZERO, dt, true);
                assert!(!pose.3, "no contact during the approach or first lift");
                assert_eq!(page.step(Working, Chop, Vec2::ZERO, 0., true), pose);
                match pose.0 {
                    Walk => foot = pose,
                    Idle => turns.push(pose.1),
                    Chop => {
                        assert_eq!(pose.1, 1);
                        assert!(matches!(pose.2, 6 | 7));
                        break;
                    }
                    _ => panic!("unexpected pose {pose:?}"),
                }
            }
            assert!(matches!(foot.2, 0 | 8));
            turns.dedup();
            assert_eq!(turns, [6, 7, 0, 1]);
            // A full windup, never a contact or clearing cut on arrival.
            let mut stroke = Vec::new();
            for _ in 0..fps {
                let (anim, _, frame, impact) = page.step(Working, Chop, Vec2::ZERO, dt, true);
                assert_eq!(anim, Chop);
                assert_eq!(impact, frame == 0);
                stroke.push(frame);
                if frame == 0 {
                    break;
                }
            }
            stroke.dedup();
            assert!(stroke.ends_with(&[9, 10, 11, 12, 13, 14, 15, 0]));
        }
    }

    #[test]
    fn workers_take_up_the_tool_before_its_first_stroke() {
        use shared::CitizenActivity::{Building, ToWork, Working};
        use CitizenAnim::*;
        for (era, job, descent, first) in [
            (1, Sow, None, 2..=2),
            (1, Reap, None, 0..=0),
            (1, Mine, None, 6..=7),
            (1, Hammer, None, 4..=5),
            (1, Saw, Some(Kneel), 0..=0),
            (3, Mine, Some(DrillKneel), 0..=0),
            (3, Chop, None, 0..=0),
            (4, Mine, None, 0..=0),
        ] {
            let mut page = Page::worker(era);
            let dt = 1. / 24.;
            let task = if matches!(job, Saw | Hammer) {
                Building
            } else {
                Working
            };
            page.step(ToWork, job, -Vec2::Y * 0.1, dt, true);
            let mut poses = vec![];
            let mut started = false;
            for _ in 0..24 {
                let (anim, row, frame, impact) = page.step(task, job, Vec2::ZERO, dt, true);
                assert!(!impact);
                if matches!(anim, Walk | Idle) {
                    continue;
                }
                assert_eq!(row, 1);
                if anim == job {
                    assert!(first.contains(&frame), "{era} {job:?} {frame}");
                    started = true;
                    break;
                }
                assert_eq!(Some(anim), descent);
                poses.push(frame);
            }
            assert!(started);
            poses.dedup();
            assert!(poses
                .into_iter()
                .eq(0..if descent.is_some() { 8 } else { 0 }));
        }
    }

    #[test]
    fn kneeling_workers_stand_on_the_spot_then_take_a_step() {
        use shared::CitizenActivity::{Building, ToWork, Working};
        use CitizenAnim::*;
        for (era, task, job, rise, fps) in [
            (1, Building, Saw, Kneel, 30),
            (3, Working, Mine, DrillKneel, 60),
            (4, Building, Saw, Kneel, 120),
        ] {
            let mut page = Page::worker(era);
            let dt = 1. / fps as f32;
            let step = -Vec2::Y * 2.625 * dt;
            let original = page.step(task, job, Vec2::ZERO, dt, true);
            assert_eq!(original.0, job);
            let planted = page.feet();
            let mut frames = Vec::new();
            for _ in 0..fps / 2 {
                let pose = page.step(ToWork, job, step, dt, true);
                assert!(!pose.3);
                if pose.0 == Walk {
                    assert!(matches!(pose.2, 0 | 8));
                    break;
                }
                assert_eq!((pose.0, pose.1), (rise, original.1));
                assert!(page.feet().distance(planted) < 1e-4);
                assert_eq!(page.step(ToWork, job, Vec2::ZERO, 0., true), pose);
                frames.push(pose.2);
            }
            assert!((frames.len() as f32 * dt - 1. / 6.).abs() <= dt + 1e-5);
            frames.dedup();
            assert!(frames.len() >= 4 && frames.windows(2).all(|p| p[0] > p[1]));
            // The first stride releases the whole offset.
            for _ in 0..fps / 4 {
                assert_eq!(page.step(ToWork, job, step, dt, true).0, Walk);
            }
            let world = page.app.world();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            assert_eq!(world.get::<CitizenVisual>(root).unwrap().stance, Vec2::ZERO);
        }
    }

    #[test]
    fn workers_fall_from_the_visible_height_of_their_tool() {
        use crate::presentation::{casualties, destruction};
        use shared::CitizenActivity::{Building, ToWork, Working};
        use CitizenAnim::*;
        for (era, task, job, leaving, low) in [
            (1, Building, Saw, 0, true),
            (3, Working, Mine, 0, true),
            (1, Working, Mine, 0, false),
            (4, Working, Mine, 0, false),
            (3, Working, Mine, 2, true),
            (4, Building, Saw, 6, false),
            (4, Building, Hammer, 0, false),
        ] {
            let mut page = Page::worker(era);
            let fall = page.look(era).fall.as_ref().unwrap().layers.clone();
            page.arrive(&fall);
            page.app
                .init_resource::<destruction::DamageArt>()
                .add_systems(Update, casualties::animate.after(sync_team_layers));
            let dt = 1. / 48.;
            let mut pose = page.step(task, job, Vec2::ZERO, dt, true);
            assert_eq!(pose.0, job);
            for _ in 0..leaving {
                pose = page.step(ToWork, job, -Vec2::Y * 0.05, dt, true);
            }
            let world = page.app.world_mut();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            let mut session = world.non_send_mut::<SimSession>();
            let mut snapshot = session.current.clone().unwrap();
            snapshot.tick += 1;
            snapshot.entities.clear();
            session.show(snapshot, false);
            drop(session);
            page.app.update();
            let body = page.app.world().get::<Sprite>(root).unwrap();
            assert_eq!(body.image, fall.base);
            assert_eq!(
                body.texture_atlas.as_ref().unwrap().index,
                pose.1 * 22 + if low { 15 } else { 0 },
                "{era} {pose:?}"
            );
        }
    }

    #[test]
    fn arrival_is_interruptible_and_never_replayed_on_reveal_or_crop_change() {
        use shared::CitizenActivity::{Building, ToWork, Working};
        use CitizenAnim::*;
        let mut page = Page::worker(1);
        let dt = 1. / 60.;
        let stop = Vec2::ZERO;
        // Already working when loaded. Don't stage an artificial descent.
        assert_eq!(page.step(Building, Saw, stop, dt, true).0, Saw);
        assert_eq!(page.step(ToWork, Sow, -Vec2::Y * 0.04, dt, true).0, Kneel);
        // Finish the rise, then give a fresh order during the next arrival.
        assert_eq!(page.step(ToWork, Sow, -Vec2::Y * 0.4, 0.16, true).0, Walk);
        assert_eq!(page.step(Working, Sow, stop, dt, true).0, Idle);
        // A new order owns the very next frame, including its facing.
        let order = page.step(ToWork, Mine, -Vec2::X * 0.04, dt, true);
        assert_eq!((order.0, order.1), (Walk, 8));
        assert_eq!(page.step(Working, Mine, stop, dt, true).0, Idle);
        assert_eq!(page.step(Working, Mine, stop, dt, false).0, Mine);
        assert_eq!(page.step(Working, Mine, stop, dt, true).0, Mine);
        assert_eq!(page.step(Working, Sow, stop, dt, true).0, Sow);
        assert_eq!(page.step(Working, Reap, stop, dt, true).0, Reap);
        page.step(ToWork, Saw, -Vec2::Y * 0.04, dt, false);
        assert_eq!(page.step(Building, Saw, stop, dt, true).0, Saw);
    }

    #[test]
    fn kneeling_is_reversible_and_interruptible_even_mid_step() {
        use crate::presentation::work_transition;
        use CitizenAnim::{Chop, DrillKneel, Hammer, Idle, Kneel, Mine, Row, Saw, Walk};
        let mut page = Page::new();
        page.load(&[1, 3, 4]);
        for (era, job, pose) in [(1, Saw, Kneel), (3, Mine, DrillKneel), (4, Saw, Kneel)] {
            // A slow download cannot hold a worker in a transition.
            let dt = 1.0 / 24.0;
            assert_eq!(work_transition(Idle, job, 0., dt, page.look(era)), None);
            assert_eq!(work_transition(job, Walk, 0., dt, page.look(era)), None);
            page.arrive(&page.clip(era, pose));
            let look = page.look(era);
            assert_eq!(work_transition(Walk, job, 0., dt, look), Some((pose, 0.)));
            assert_eq!(work_transition(job, job, 0., dt, look), None);
            assert_eq!(work_transition(pose, job, 7.5 * dt, dt, look), None);
            assert_eq!(work_transition(job, Idle, 0., dt, look).unwrap().0, pose);
            for i in 0..8 {
                let time = i as f32 * dt;
                assert_eq!(
                    work_transition(pose, job, time, 0., look),
                    Some((pose, time))
                );
                for order in [Row, Hammer, Chop] {
                    assert_eq!(work_transition(pose, order, time, dt, look), None);
                }
                if let Some((up, t)) = work_transition(pose, Walk, time, dt, look) {
                    assert_eq!(up, pose);
                    assert!(t < time - dt);
                } else {
                    assert!(time <= 2. * dt);
                }
                if let Some((up, t)) = work_transition(pose, Idle, time, dt, look) {
                    assert_eq!(up, pose);
                    assert!(t < time);
                    let resumed = work_transition(pose, job, t, dt, look).unwrap();
                    assert!((resumed.1 - time).abs() < 1e-5);
                } else {
                    assert!(time <= dt);
                }
            }
        }
        // The pickaxe is used standing.
        assert_eq!(work_transition(Idle, Mine, 0., 0.02, page.look(1)), None);
        assert_eq!(work_transition(Idle, Mine, 0., 0.02, page.look(4)), None);
    }

    #[test]
    fn a_unit_keeps_its_old_look_until_there_is_any_of_the_new_one() {
        let mut page = Page::new();
        let old = page.clip(1, CitizenAnim::Idle);
        page.arrive(&old);
        assert_eq!(page.drawn(), images(&old));
        // The new look is asked for while the empire advances.
        page.load(&[1, 2]);
        assert_eq!(page.drawn(), images(&old));
        page.reach_the_middle_ages();
        assert_eq!(page.drawn(), images(&old));
        assert_eq!(page.drawn(), images(&old));
        // Any of it will do to change into, and then its own.
        let walk = page.clip(2, CitizenAnim::Walk);
        page.arrive(&walk);
        assert_eq!(page.drawn(), images(&walk));
        let idle = page.clip(2, CitizenAnim::Idle);
        page.arrive(&idle);
        assert_eq!(page.drawn(), images(&idle));
    }

    #[test]
    fn a_unit_whose_old_look_is_gone_stays_as_it_was_last_drawn() {
        let mut page = Page::new();
        let old = page.clip(1, CitizenAnim::Idle);
        page.arrive(&old);
        assert_eq!(page.drawn(), images(&old));
        page.reach_the_middle_ages();
        page.load(&[2]);
        for _ in 0..3 {
            assert_eq!(page.drawn(), images(&old));
        }
        let idle = page.clip(2, CitizenAnim::Idle);
        page.arrive(&idle);
        assert_eq!(page.drawn(), images(&idle));
    }

    #[test]
    fn a_unit_nobody_has_seen_yet_is_drawn_as_soon_as_its_body_comes() {
        let mut page = Page::new();
        let own = page.clip(1, CitizenAnim::Idle);
        // With nothing to stand in for it, its own sheet is on the sprite, to
        // show in the frame that it comes.
        assert_eq!(page.drawn(), images(&own));
        page.arrive(&page.clip(1, CitizenAnim::Chop));
        assert_eq!(page.drawn(), images(&page.clip(1, CitizenAnim::Chop)));
        page.arrive(&own);
        assert_eq!(page.drawn(), images(&own));
    }

    #[test]
    fn worksite_impacts_require_the_same_visible_job_and_real_sheet() {
        use crate::presentation::worksite::{finish, Mote};
        use crate::sound::{Cue, WorldSound};
        use shared::{BuildingType, CitizenActivity, CitizenState};
        let mut page = Page::new();
        // The borrowed hammer is also 18 frames, like the missing pick.
        page.arrive(&page.clip(1, CitizenAnim::Hammer));
        page.app
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ))
            .add_message::<WorldSound>()
            .add_systems(Update, finish.after(sync_presentation));
        page.app.update();
        let world = page.app.world_mut();
        let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
        world.entity_mut(root).insert(ViewVisibility::VISIBLE);
        let mut snapshot = world.non_send::<SimSession>().current.clone().unwrap();
        let [x, _, z] = snapshot.entities[0].position;
        let mine = EntityId(page.citizen.0 + 1);
        snapshot.entities.push(crate::dev_capture::scene_piece(
            mine,
            PlayerId(1),
            EntityType::Building(BuildingType::Mine),
            x + 3.,
            z,
        ));
        let mut draw = |page: &mut Page, site: EntityId, hidden: bool, jump: bool| {
            snapshot.tick += 1;
            let worker = &mut snapshot.entities[0];
            worker.inside = hidden.then_some(site);
            worker.citizen = Some(CitizenState {
                activity: CitizenActivity::Working,
                building: Some(site),
                facing: Some([x + 1., z]),
            });
            snapshot.entities[1].id = site;
            let world = page.app.world_mut();
            world
                .non_send_mut::<SimSession>()
                .show(snapshot.clone(), jump);
            // Cross the impact in this update if the pose is eligible.
            world.get_mut::<CitizenVisual>(root).unwrap().clock = 17.5 / 24.75;
            page.app.update();
            let world = page.app.world_mut();
            let cues = world
                .resource_mut::<Messages<WorldSound>>()
                .drain()
                .map(|event| event.cue)
                .collect::<Vec<_>>();
            (cues, world.query::<&Mote>().iter(world).count())
        };
        assert_eq!(draw(&mut page, mine, false, false), (vec![], 0));
        assert_eq!(draw(&mut page, mine, false, false), (vec![], 0));
        page.arrive(&page.clip(1, CitizenAnim::Mine));
        assert_eq!(draw(&mut page, mine, false, false), (vec![], 0));
        assert_eq!(draw(&mut page, mine, false, false), (vec![Cue::Pick], 1));
        let other = EntityId(mine.0 + 1);
        assert_eq!(draw(&mut page, other, false, false), (vec![], 0));
        assert_eq!(draw(&mut page, other, true, false), (vec![], 0));
        assert_eq!(draw(&mut page, other, false, false), (vec![], 0));
        assert_eq!(draw(&mut page, other, false, false), (vec![Cue::Pick], 1));
        assert_eq!(draw(&mut page, other, false, true), (vec![], 0));
    }

    #[test]
    fn an_axe_hit_moves_only_the_worked_tree_and_drops_leaves_from_its_crown() {
        use crate::presentation::worksite::{finish, shake, Mote};
        use crate::presentation::{spawn_node, NodeVisuals, SimVisual};
        use crate::render::pictures::{Cover, Covers};
        use shared::{BuildingType, CitizenActivity, CitizenState, ResourceType, WorkplaceState};

        let mut page = Page::new();
        page.arrive(&page.clip(1, CitizenAnim::Chop));
        page.app
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ))
            .add_message::<crate::sound::WorldSound>()
            .init_resource::<NodeVisuals>()
            .init_resource::<Covers>()
            .add_systems(Update, (shake, finish).chain().after(sync_presentation));
        let world = page.app.world_mut();
        let session = world.non_send::<SimSession>();
        let info = session.info.as_ref().unwrap();
        let mut scene = session.current.clone().unwrap();
        let mut trees = info.nodes().iter().filter(|node| {
            node.resource == ResourceType::Wood
                && info.map().is_land(node.position[0] - 1., node.position[2])
        });
        let [other, tree] = std::array::from_fn(|_| *trees.next().unwrap());
        let [x, _, z] = tree.position;
        let camp = EntityId(page.citizen.0 + 1);
        scene.entities[0].position = [x - 1., 0., z];
        scene.entities[0].citizen = Some(CitizenState {
            activity: CitizenActivity::Working,
            building: Some(camp),
            facing: Some([x, z]),
        });
        let mut site = crate::dev_capture::scene_piece(
            camp,
            PlayerId(1),
            EntityType::Building(BuildingType::LumberCamp),
            x + 3.,
            z,
        );
        site.workplace = Some(WorkplaceState {
            resource: ResourceType::Wood,
            workers: 1,
            slots: 2,
            city_boost: 0,
            nodes: vec![other.id, tree.id],
        });
        scene.entities.push(site);
        world.non_send_mut::<SimSession>().show(scene.clone(), true);
        let [nearby, trunk] = [other, tree].map(|node| {
            let root = spawn_node(
                &mut world.commands(),
                None,
                &node,
                shared::Biome::Temperate,
                true,
            );
            world
                .resource_mut::<NodeVisuals>()
                .roots
                .insert(node.id, root);
            root
        });
        world.flush();
        let rest = *world.get::<Transform>(trunk).unwrap();
        let image = world.get::<Sprite>(trunk).unwrap().image.id();
        world
            .resource::<Covers>()
            .put(image, Cover::of(&[255; 4], UVec2::ONE));
        page.app.update();
        let world = page.app.world_mut();
        let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
        world.entity_mut(root).insert(ViewVisibility::VISIBLE);
        let mut draw = |page: &mut Page, phase: f32, jump| {
            let world = page.app.world_mut();
            scene.tick += 1;
            world.non_send_mut::<SimSession>().show(scene.clone(), jump);
            world.get_mut::<CitizenVisual>(root).unwrap().clock = phase / 12.5;
            page.app.update();
            let world = page.app.world_mut();
            assert_eq!(
                world.get::<Transform>(nearby).unwrap().rotation,
                Quat::IDENTITY
            );
            let at = *world.get::<Transform>(trunk).unwrap();
            assert_eq!(at.translation, rest.translation);
            let feet = *world.get::<Transform>(root).unwrap();
            let mut leaves = world.query_filtered::<&Transform, With<Mote>>();
            let mut count = 0;
            for leaf in leaves.iter(world) {
                let p = feet.transform_point(leaf.translation) - rest.translation;
                assert!((26.0..35.0).contains(&p.y), "{p:?}");
                count += 1;
            }
            (at.rotation, count)
        };
        assert_eq!(draw(&mut page, 15.5, false), (rest.rotation, 0));
        let (turn, count) = draw(&mut page, 15.5, false);
        assert!(turn.z < 0. && turn.z > -0.015);
        assert_eq!(count, 0);
        assert!(draw(&mut page, 17., false).0.z.abs() < turn.z.abs());
        assert_eq!(draw(&mut page, 57.5, false), (turn, 2));
        assert_eq!(draw(&mut page, 58., true), (rest.rotation, 0));
        page.app
            .world_mut()
            .get_mut::<SimVisual>(trunk)
            .unwrap()
            .revealed = false;
        assert_eq!(draw(&mut page, 57.5, false), (rest.rotation, 0));
        assert_eq!(draw(&mut page, 57.5, false), (rest.rotation, 0));
    }

    #[test]
    fn a_citizen_guards_between_confirmed_blows_and_falls_standing() {
        use crate::presentation::{casualties, destruction};
        use CitizenAnim::{Attack, Idle};
        let mut page = Page::worker(1);
        let attack = page.clip(1, Attack);
        let idle = page.clip(1, Idle);
        let fall = page.look(1).fall.as_ref().unwrap().layers.clone();
        page.arrive(&fall);
        page.app
            .init_resource::<destruction::DamageArt>()
            .add_systems(Update, casualties::animate.after(sync_team_layers));
        let world = page.app.world_mut();
        let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
        let mut session = world.non_send_mut::<SimSession>();
        let mut snapshot = session.current.clone().unwrap();
        let mut foe = snapshot.entities[0].clone();
        foe.id = EntityId(page.citizen.0 + 1);
        foe.owner = Some(PlayerId(2));
        foe.position[0] += 0.5;
        snapshot.entities[0].combat = Some(shared::CombatState {
            target: foe.id,
            strikes: 0,
            in_range: true,
        });
        snapshot.entities.push(foe);
        session.show(snapshot.clone(), true);
        drop(session);
        // The chopping sheet is available, but the mallet is still loading.
        assert_eq!(page.drawn(), images(&idle));
        page.arrive(&attack);
        for (tick, strikes, pose) in [(1, 0, 0), (2, 1, 9), (5, 1, 13), (11, 1, 0), (32, 2, 9)] {
            snapshot.tick = tick;
            snapshot.entities[0].combat.as_mut().unwrap().strikes = strikes;
            let mut session = page.app.world_mut().non_send_mut::<SimSession>();
            session.show(snapshot.clone(), false);
            session.alpha = 0.;
            drop(session);
            assert_eq!(page.drawn(), images(&attack));
            let body = page.app.world().get::<Sprite>(root).unwrap();
            assert_eq!(body.texture_atlas.as_ref().unwrap().index, pose);
        }
        snapshot.tick += 1;
        snapshot.entities.remove(0);
        page.app
            .world_mut()
            .non_send_mut::<SimSession>()
            .show(snapshot, false);
        page.app.update();
        let body = page.app.world().get::<Sprite>(root).unwrap();
        assert_eq!(body.image, fall.base);
        assert_eq!(body.texture_atlas.as_ref().unwrap().index, 0);
    }

    #[test]
    fn a_visible_arrow_delays_the_flinch_until_contact() {
        incoming_arrow(None);
    }

    #[test]
    fn a_melee_blow_takes_priority_over_an_arrow() {
        incoming_arrow(Some(1));
        incoming_arrow(Some(3));
    }

    fn incoming_arrow(melee: Option<u32>) {
        use crate::arrows::{fly_arrows, loose_arrows, Arrow, Effect};
        use crate::dev_capture::{scene_piece, scene_player};
        use crate::sound::WorldSound;
        let mut page = Page::worker(1);
        if melee.is_some() {
            page.load(&[1, 2]);
            page.arrive(&page.clip(2, CitizenAnim::Idle));
            page.arrive(&page.clip(2, CitizenAnim::Attack));
        }
        page.app
            .add_message::<WorldSound>()
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ))
            .add_systems(
                Update,
                (loose_arrows, fly_arrows).chain().after(sync_presentation),
            );
        let world = page.app.world_mut();
        let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
        let mut session = world.non_send_mut::<SimSession>();
        let mut snapshot = session.current.clone().unwrap();
        let [x, _, z] = snapshot.entities[0].position;
        let mut rival = scene_player(PlayerId(2), "medieval_age");
        rival.researched_techs.push("archer_2".into());
        snapshot.players.retain(|p| p.id == PlayerId(1));
        snapshot.players.push(rival);
        snapshot.entities.push(scene_piece(
            EntityId(page.citizen.0 + 1),
            PlayerId(2),
            EntityType::Unit(UnitType::Archer),
            x + 5.,
            z,
        ));
        if melee.is_some() {
            snapshot.entities.push(scene_piece(
                EntityId(page.citizen.0 + 2),
                PlayerId(2),
                EntityType::Unit(UnitType::Citizen),
                x + 0.5,
                z,
            ));
        }
        session.show(snapshot.clone(), true);
        drop(session);
        page.app.update();
        let hp = snapshot.entities[0].health.as_mut().unwrap();
        hp.0 -= 1;
        snapshot.entities[1].combat = Some(shared::CombatState {
            target: page.citizen,
            strikes: 1,
            in_range: true,
        });
        // The arrow takes 278 ms. The old 240 ms reaction was over by then.
        for frame in 1..=12 {
            snapshot.tick += 1;
            if melee == Some(frame) {
                snapshot.entities[0].health.as_mut().unwrap().0 -= 1;
                snapshot.entities[2].combat = snapshot.entities[1].combat;
            }
            if melee.is_none() {
                // Travel across the line of fire during the flight.
                snapshot.entities[0].position[2] += 0.09;
            }
            page.app
                .world_mut()
                .non_send_mut::<SimSession>()
                .show(snapshot.clone(), false);
            page.app.update();
            let world = page.app.world_mut();
            assert_eq!(
                world.query::<&Arrow>().iter(world).count(),
                usize::from(frame < 6)
            );
            let body = *world.get::<Transform>(root).unwrap();
            let contact = melee.unwrap_or(6);
            assert_eq!(
                body.scale.y < 1.,
                frame > contact && frame <= contact + 4,
                "frame {frame}, melee {melee:?}"
            );
            if frame == 6 && melee.is_none() {
                let site = world
                    .query_filtered::<&Transform, With<Effect>>()
                    .single(world)
                    .unwrap();
                assert_eq!(
                    site.translation.truncate(),
                    body.translation.truncate() + Vec2::Y * 18.
                );
            }
        }
    }

    #[test]
    fn the_armoured_car_rolls_backwards_between_confirmed_shots() {
        use crate::dev_capture::{scene_piece, scene_player};
        use crate::render::Need;
        use CitizenAnim::{Attack, Idle, Walk};
        let mut page = Page::new();
        page.app
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                std::time::Duration::from_millis(50),
            ));
        let world = page.app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let kind = UnitType::MountedArcher;
        let ([idle, roll, shot], step) =
            world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
                let mut art = world.resource_mut::<ArtAssets>();
                let need = Need::Unit(kind, Culture::European, 4.into());
                art.load_now(&[need].into(), &server, &mut layouts);
                let car = art.unit(kind, Culture::European, 4).unwrap();
                let walk = car.anim(Walk);
                (
                    [Idle, Walk, Attack].map(|anim| car.anim(anim).layers.clone()),
                    walk.stride.unwrap() / walk.frames as f32,
                )
            });
        for clip in [&idle, &roll, &shot] {
            page.arrive(clip);
        }
        let mut session = page.app.world_mut().non_send_mut::<SimSession>();
        let mut snapshot = session.current.clone().unwrap();
        let owner = PlayerId(1);
        let mut player = scene_player(owner, "modern_age");
        player
            .researched_techs
            .extend((2..=4).map(|t| format!("mounted_archer_{t}")));
        snapshot.players = vec![player];
        let [x, _, z] = snapshot.entities[0].position;
        let target = EntityId(page.citizen.0 + 1);
        let car = |id, at| scene_piece(id, owner, EntityType::Unit(kind), at, z);
        snapshot.entities = vec![car(page.citizen, x), car(target, x + 1.)];
        session.show(snapshot.clone(), true);
        drop(session);
        assert_eq!(page.drawn(), images(&idle));

        // The foe stays directly east in row zero. Both shots in the
        // burst survive the retreat. The wheels resume at the distance
        // travelled, and a gap holds that pose. A new shot wins.
        for (steps, strikes, clip, frame) in [
            // At 50 ms per draw the 24 fps burst shows both flashes
            // (0 and 2) and both recoil poses before the car rolls.
            (0., 1, &shot, 0),
            (0., 1, &shot, 1),
            (1., 1, &shot, 2),
            (1., 1, &shot, 3),
            (2., 1, &roll, 10),
            (2., 1, &roll, 10),
            (1., 1, &roll, 11),
            (1., 2, &shot, 0),
        ] {
            snapshot.tick += 1;
            snapshot.entities[0].position[0] = x - steps * step;
            snapshot.entities[0].combat = Some(shared::CombatState {
                target,
                strikes,
                in_range: true,
            });
            page.app
                .world_mut()
                .non_send_mut::<SimSession>()
                .show(snapshot.clone(), false);
            assert_eq!(page.drawn(), images(clip));
            let world = page.app.world();
            let root = world.resource::<VisualMap>().root(page.citizen).unwrap();
            let sprite = world.get::<Sprite>(root).unwrap();
            assert_eq!(sprite.texture_atlas.as_ref().unwrap().index, frame);
        }
    }
}
