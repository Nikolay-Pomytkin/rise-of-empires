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
                row * 12 + if ready { 8 } else { 0 }
            );
        }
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
                for order in [Walk, Row, Hammer, Chop] {
                    assert_eq!(work_transition(pose, order, time, dt, look), None);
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
            (0., 1, &shot, 0),
            (0., 1, &shot, 0),
            (1., 1, &shot, 1),
            (1., 1, &shot, 1),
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
