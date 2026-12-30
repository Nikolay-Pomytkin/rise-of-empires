use super::*;
use crate::{
    crops::{grow_crops, FarmCrops, FarmStages},
    dev_capture::{scene_piece, scene_player},
    fog::FogOfWar,
    game_state::{GameState, PlayerCultures},
    input::{InputState, SelectionState},
    overlays::sync_team_layers,
    presentation::{passage, sync_presentation, VisualMap},
    render::{curved_walls::CurvedWallNetwork, load_art_assets, Layered, ShownBars, StartArt},
    session::{DEFAULT_SEED, DEFAULT_TICK_RATE},
    settings::Settings,
};
use shared::{MerchantState, PlayerId, WorldSnapshot};

const ME: PlayerId = PlayerId(1);
const ID: EntityId = EntityId(1);

/// Real presentation schedule, with manually signalled asset arrivals.
struct Scene {
    app: App,
    schedule: Schedule,
    snapshot: WorldSnapshot,
}

impl Scene {
    fn new() -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<crate::render::harvest::Harvest>()
            .init_asset::<TextureAtlasLayout>()
            .init_resource::<VisualMap>()
            .init_resource::<ShownBars>()
            .init_resource::<FarmStages>()
            .init_resource::<SelectionState>()
            .init_resource::<PlayerCultures>()
            .init_resource::<InputState>()
            .init_resource::<Settings>()
            .init_resource::<CurvedWallNetwork>()
            .insert_resource(State::new(GameState::InGame))
            .insert_resource(FogOfWar::new(4, Handle::default(), Handle::default()))
            .add_systems(Startup, load_art_assets);
        // Only run startup. This fixture provides the images itself and
        // has no PNG loader, so pumping asset events would report a
        // delayed mask as a permanent failure.
        app.world_mut().run_schedule(Startup);
        let mut session = SimSession::default();
        session.start_skirmish(
            DEFAULT_TICK_RATE,
            DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let world = app.world_mut();
        world.insert_non_send(session);
        world.resource_mut::<SelectionState>().selected.push(ID);
        let server = world.resource::<AssetServer>().clone();
        world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
            let mut art = world.resource_mut::<ArtAssets>();
            let eras = [1, 2, 3, 4];
            art.load_looks(
                &eras.map(|era| (Culture::European, era)),
                &eras,
                StartArt::All,
                &server,
                &mut layouts,
            );
            let needs = eras.map(|era| {
                crate::render::Need::Unit(
                    UnitType::Merchant,
                    Culture::European,
                    crate::session::UnitLook::Era(era),
                )
            });
            art.load_now(&needs.into(), &server, &mut layouts);
            let idle = art
                .unit(UnitType::Merchant, Culture::European, 2)
                .unwrap()
                .anim(CitizenAnim::Idle)
                .layers
                .clone();
            art.arrive(&idle);
        });
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.players.push(scene_player(ME, "medieval_age"));
        let mut schedule = Schedule::default();
        schedule.add_systems(
            (
                sync_presentation,
                grow_crops,
                passage::finish,
                sync_team_layers,
            )
                .chain(),
        );
        Self {
            app,
            schedule,
            snapshot,
        }
    }

    fn arrive(&mut self, layers: Layered) {
        let mut images = self.app.world_mut().resource_mut::<Assets<Image>>();
        for image in [Some(layers.base), layers.team].into_iter().flatten() {
            images.insert(image.id(), Image::default()).unwrap();
        }
    }

    fn load(&mut self, name: &str, era: u8) {
        let art = self.app.world().resource::<ArtAssets>();
        self.arrive(
            art.cultured_sprite(name, Culture::European, era)
                .unwrap()
                .layers
                .clone(),
        );
    }

    fn show(&mut self, tick: u64) -> VisualLink {
        let world = self.app.world_mut();
        let seek = tick <= self.snapshot.tick;
        self.snapshot.tick = tick;
        world
            .non_send_mut::<SimSession>()
            .show(self.snapshot.clone(), seek);
        self.schedule.run(world);
        world.resource::<VisualMap>().entities[&ID]
    }

    fn merchant(&mut self) {
        let session = self.app.world().non_send::<SimSession>();
        let site = session.info.as_ref().unwrap().rares()[0];
        let (x, z) = shared::spot(site.at(), 0);
        let mut unit = scene_piece(ID, ME, EntityType::Unit(UnitType::Merchant), x, z);
        unit.merchant = Some(MerchantState {
            site: site.id,
            deployed: false,
        });
        self.snapshot.entities = vec![unit];
        self.load(CAMP_ART, 2);
    }

    fn town(&mut self) {
        use BuildingType::*;
        self.snapshot.entities = [TownCenter, Farm, Market, Barracks, Library, Temple]
            .into_iter()
            .zip([(0., 0.), (5., 0.), (-5., 0.), (0., 5.), (0., -5.), (5., 5.)])
            .enumerate()
            .map(|(i, (kind, (x, z)))| {
                scene_piece(EntityId(i as u64 + 1), ME, EntityType::Building(kind), x, z)
            })
            .collect();
        self.snapshot.entities[5].construction = Some(0.99);
    }

    fn alpha(&self, id: Entity) -> f32 {
        self.app.world().get::<Sprite>(id).unwrap().color.alpha()
    }
}

#[test]
fn the_merchant_assembles_stock_then_roof_without_losing_selection() {
    let mut scene = Scene::new();
    scene.merchant();
    let spot = scene.snapshot.entities[0].position;
    scene.snapshot.entities[0].position[0] += 3.;
    let link = scene.show(0);
    scene.show(10);
    assert!(scene.app.world().get::<Project>(link.root).is_none());
    scene.snapshot.entities[0].position = spot;
    scene.show(11);
    assert!(scene.app.world().get::<Project>(link.root).is_none());
    scene.show(12);
    let world = scene.app.world();
    let pick = world.get::<SimVisual>(link.root).unwrap().pick;
    let parts = world.get::<Project>(link.root).unwrap().parts.clone();
    assert_eq!(parts.len(), 12);
    scene.show(52);
    assert_eq!(scene.alpha(parts[0]), 1.);
    assert_eq!(scene.alpha(parts[6]), 0.);
    assert_eq!(scene.alpha(link.root), 1.);
    scene.show(124);
    let world = scene.app.world();
    assert_eq!(world.get::<SimVisual>(link.root).unwrap().pick, pick);
    assert_eq!(
        world.get::<Visibility>(link.ring),
        Some(&Visibility::Visible)
    );
    assert!((0.4..1.).contains(&scene.alpha(parts[6])));
    assert_eq!(scene.alpha(parts[6]), scene.alpha(parts[7]));
    assert!(scene.alpha(link.root) < 0.2);
    let width = world
        .get::<Sprite>(link.ring)
        .unwrap()
        .custom_size
        .unwrap()
        .x;
    assert!(width > link.footprint);
    scene.snapshot.entities[0]
        .merchant
        .as_mut()
        .unwrap()
        .deployed = true;
    let camp = scene.show(172);
    assert!(camp.camped && camp.footprint > width);
    assert_eq!(
        scene.app.world().get::<Visibility>(camp.ring),
        Some(&Visibility::Visible)
    );
    assert!(parts
        .into_iter()
        .all(|id| scene.app.world().get_entity(id).is_err()));
}

#[test]
fn an_age_change_does_not_restart_a_camp_or_show_the_merchant_again() {
    let mut scene = Scene::new();
    scene.merchant();
    let root = scene.show(0).root;
    scene.show(1);
    scene.show(121);
    let alpha = scene.alpha(root);
    assert!(alpha < 0.1);
    scene.snapshot.players[0] = scene_player(ME, "industrial_age");
    for tick in [122, 130] {
        assert_eq!(scene.show(tick).root, root);
        assert!(scene.alpha(root) <= alpha);
        assert!(scene.app.world().get::<Project>(root).is_some());
    }
    scene.load(CAMP_ART, 3);
    scene.show(131);
    assert!(scene.alpha(root) <= alpha);
    scene.snapshot.entities[0]
        .merchant
        .as_mut()
        .unwrap()
        .deployed = true;
    let camp = scene.show(161);
    assert!(camp.camped);
    assert_eq!(camp.era, 3);
}

#[test]
fn deployment_holds_on_pause_and_catches_up_after_a_late_arrival() {
    let mut scene = Scene::new();
    scene.merchant();
    let root = scene.show(0).root;
    scene.show(1);
    scene.show(81);
    let project = scene.app.world().get::<Project>(root).unwrap();
    let posts = project.parts[4];
    let target = project.target_pick;
    let alpha = scene.alpha(posts);
    assert!((0.1..0.9).contains(&alpha));
    scene
        .app
        .world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs(2));
    scene.schedule.run(scene.app.world_mut());
    assert_eq!(scene.alpha(posts), alpha);
    scene.snapshot.entities[0]
        .merchant
        .as_mut()
        .unwrap()
        .deployed = true;
    assert_eq!(scene.show(82).root, root);
    assert_eq!(
        scene.app.world().get::<SimVisual>(root).unwrap().pick,
        target
    );
    assert!(scene.show(92).camped);
    assert!(scene.app.world().get_entity(posts).is_err());
}

#[test]
fn a_late_camp_mask_keeps_the_trader_visible_then_assembles_quickly() {
    let mut scene = Scene::new();
    scene.merchant();
    let mask = scene
        .app
        .world()
        .resource::<ArtAssets>()
        .cultured_sprite(CAMP_ART, Culture::European, 2)
        .unwrap()
        .layers
        .team
        .clone()
        .unwrap();
    scene
        .app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .remove(mask.id());
    let root = scene.show(0).root;
    scene.show(1);
    scene.snapshot.entities[0]
        .merchant
        .as_mut()
        .unwrap()
        .deployed = true;
    assert_eq!(scene.show(161).root, root);
    assert_eq!(scene.alpha(root), 1.);
    assert!(scene.app.world().get::<Project>(root).is_none());
    scene.load(CAMP_ART, 2);
    assert_eq!(scene.show(162).root, root);
    scene.show(167);
    assert!((0.1..0.9).contains(&scene.alpha(root)));
    assert!(scene.show(171).camped);
}

#[test]
fn interruption_fog_and_seek_discard_all_setup_parts() {
    let mut scene = Scene::new();
    scene.merchant();
    let root = scene.show(0).root;
    let job = scene.snapshot.entities[0].merchant;
    for start in [1, 151, 301] {
        scene.show(start);
        scene.show(start + 120);
        let parts = scene
            .app
            .world()
            .get::<Project>(root)
            .unwrap()
            .parts
            .clone();
        match start {
            1 => scene.snapshot.entities[0].merchant = None,
            151 => {
                scene
                    .app
                    .world_mut()
                    .resource_mut::<SelectionState>()
                    .active_player = PlayerId(2)
            }
            _ => {}
        }
        scene.show(if start == 301 { 10 } else { start + 121 });
        assert_eq!(scene.alpha(root), 1.);
        assert!(parts
            .into_iter()
            .all(|id| scene.app.world().get_entity(id).is_err()));
        scene.snapshot.entities[0].merchant = job;
        scene
            .app
            .world_mut()
            .resource_mut::<SelectionState>()
            .active_player = ME;
    }
}

#[test]
fn the_fifth_neighbour_brings_up_wings_only_after_the_art_arrives() {
    let mut scene = Scene::new();
    scene.town();
    let old = scene.show(0);
    scene.show(1);
    scene.snapshot.entities[5].construction = None;
    assert_eq!(scene.show(2).root, old.root);
    assert!(scene.app.world().get::<Project>(old.root).is_none());
    scene.load("town_center_large", 2);
    scene.show(3);
    let parts = scene
        .app
        .world()
        .get::<Project>(old.root)
        .unwrap()
        .parts
        .clone();
    assert_eq!(parts.len(), 6);
    assert_eq!(scene.show(27).root, old.root);
    assert!(scene.alpha(parts[0]) > scene.alpha(parts[2]));
    assert!(scene.alpha(parts[2]) > scene.alpha(parts[4]));
    assert_eq!(scene.alpha(old.root), 1.);
    scene.show(43);
    assert!(scene.alpha(old.root) < 0.6);
    let large = scene.show(52);
    assert_eq!(large.building_variant, Some("town_center_large"));
    assert_ne!(large.root, old.root);
    let world = scene.app.world();
    assert_eq!(
        world.get::<Visibility>(large.ring),
        Some(&Visibility::Visible)
    );
    assert!(parts.into_iter().all(|id| world.get_entity(id).is_err()));
}

#[test]
fn a_rescinded_expansion_restores_the_town_and_an_era_keeps_the_crop() {
    let mut scene = Scene::new();
    scene.town();
    scene.load("town_center_large", 2);
    let old = scene.show(0);
    let pick = scene.app.world().get::<SimVisual>(old.root).unwrap().pick;
    scene.show(1);
    scene.snapshot.entities[5].construction = None;
    scene.show(2);
    assert_ne!(
        scene.app.world().get::<SimVisual>(old.root).unwrap().pick,
        pick
    );
    scene.show(42);
    assert!(scene.alpha(old.root) < 0.6);
    scene.snapshot.entities[5].construction = Some(0.75);
    assert_eq!(scene.show(43).root, old.root);
    assert_eq!(scene.alpha(old.root), 1.);
    assert_eq!(
        scene.app.world().get::<SimVisual>(old.root).unwrap().pick,
        pick
    );
    let world = scene.app.world_mut();
    let farm = world.resource::<VisualMap>().root(EntityId(2)).unwrap();
    world.get_mut::<FarmCrops>(farm).unwrap().progress = 0.56;
    scene.snapshot.players[0] = scene_player(ME, "industrial_age");
    scene.show(44);
    let world = scene.app.world();
    let next = world.resource::<VisualMap>().root(EntityId(2)).unwrap();
    assert_ne!(next, farm);
    assert_eq!(world.get::<FarmCrops>(next).unwrap().progress, 0.56);
}

#[test]
fn farmers_cut_matching_rows_in_both_layers_only_while_ripe() {
    use crate::overlays::TeamLayer;
    use crate::render::harvest::Harvest;
    use bevy::mesh::MeshTag;
    let mut scene = Scene::new();
    scene.snapshot.entities = vec![scene_piece(
        ID,
        ME,
        EntityType::Building(BuildingType::Farm),
        0.,
        0.,
    )];
    scene.app.world_mut().non_send_mut::<SimSession>().seed = (0..100)
        .find(|seed| !crate::crops::keeps_pigs(*seed, ID))
        .unwrap();
    scene.load("farm", 2);
    let root = scene.show(0).root;
    let world = scene.app.world_mut();
    let team = world
        .query_filtered::<Entity, With<TeamLayer>>()
        .single(world)
        .unwrap();
    // A material swap on an already drawn field can briefly render a
    // selection square instead. Bind both layers at spawn, even on slow loads.
    for layer in [root, team] {
        assert!(world.get::<SpriteMaterial<Harvest>>(layer).is_some());
        assert_eq!(world.get::<MeshTag>(layer).unwrap().value, 0);
    }
    world.get_mut::<FarmCrops>(root).unwrap().progress = 0.64;
    scene.show(1);
    for layer in [root, team] {
        assert_eq!(scene.app.world().get::<MeshTag>(layer).unwrap().value, 0);
    }
    scene.load("farm_harvested", 2);
    scene.show(2);
    let world = scene.app.world_mut();
    let cover = world
        .query_filtered::<(&Sprite, &Visibility), With<crate::crops::CropFade>>()
        .iter(world)
        .filter(|(_, v)| **v == Visibility::Inherited)
        .map(|(s, _)| s.image.id())
        .collect::<Vec<_>>();
    for layer in [root, team] {
        assert!(cover.contains(&world.get::<Sprite>(layer).unwrap().image.id()));
        assert!(world.get::<SpriteMaterial<Harvest>>(layer).is_some());
        assert!((32766..=32769).contains(&world.get::<MeshTag>(layer).unwrap().value));
    }
    let materials =
        [root, team].map(|layer| world.get::<SpriteMaterial<Harvest>>(layer).unwrap().0.id());
    scene.show(3);
    let world = scene.app.world_mut();
    assert!((32766..=32769).contains(&world.get::<MeshTag>(root).unwrap().value));
    world.get_mut::<FarmCrops>(root).unwrap().progress = 0.87;
    scene.show(4);
    let world = scene.app.world_mut();
    assert!(world.get::<MeshTag>(root).unwrap().value > 64000);
    assert_eq!(
        world.get::<MeshTag>(root).unwrap().value,
        world.get::<MeshTag>(team).unwrap().value
    );
    assert_eq!(
        *world
            .query_filtered::<&Visibility, With<crate::crops::CropFade>>()
            .single(world)
            .unwrap(),
        Visibility::Hidden
    );
    world.get_mut::<FarmCrops>(root).unwrap().progress = 0.88;
    scene.show(5);
    let world = scene.app.world_mut();
    for (layer, material) in [root, team].into_iter().zip(materials) {
        assert_eq!(
            world.get::<SpriteMaterial<Harvest>>(layer).unwrap().0.id(),
            material
        );
        assert_eq!(world.get::<MeshTag>(layer).unwrap().value, 0);
    }
    // A second season reuses the same materials. The previous fade stays
    // up on the boundary even when the stubble is already in memory.
    world.get_mut::<FarmCrops>(root).unwrap().progress = 0.398;
    scene.show(6);
    scene
        .app
        .world_mut()
        .get_mut::<FarmCrops>(root)
        .unwrap()
        .progress = 0.401;
    scene.show(7);
    let world = scene.app.world_mut();
    assert_eq!(
        world
            .query_filtered::<&Visibility, With<crate::crops::CropFade>>()
            .iter(world)
            .filter(|v| **v == Visibility::Inherited)
            .count(),
        2
    );
    world.get_mut::<FarmCrops>(root).unwrap().progress = 0.52;
    scene.show(8);
    for (layer, material) in [root, team].into_iter().zip(materials) {
        let world = scene.app.world();
        assert_eq!(
            world.get::<SpriteMaterial<Harvest>>(layer).unwrap().0.id(),
            material
        );
        assert!((16382..=16385).contains(&world.get::<MeshTag>(layer).unwrap().value));
    }
}

#[test]
fn a_farm_uses_only_low_posts_then_fades_in_its_pigs_and_seeks_back() {
    use crate::render::activity::Activity;
    let mut scene = Scene::new();
    scene.snapshot.entities = vec![scene_piece(
        ID,
        ME,
        EntityType::Building(BuildingType::Farm),
        0.,
        0.,
    )];
    scene.app.world_mut().non_send_mut::<SimSession>().seed = (0..100)
        .find(|seed| crate::crops::keeps_pigs(*seed, ID))
        .unwrap();
    scene.snapshot.entities[0].construction = Some(0.15);
    let farm = scene.show(0);
    let art = scene.app.world().resource::<ArtAssets>();
    let layer = art.scaffold(3, 0, false).unwrap().layers.clone();
    scene.arrive(layer);
    scene.snapshot.entities[0].construction = Some(0.45);
    assert_eq!(scene.show(1).site.entities().count(), 1);
    let mut session = scene.app.world_mut().non_send_mut::<SimSession>();
    session.alpha = 0.5;
    let midway = crate::presentation::construction_progress(&session, &scene.snapshot.entities[0]);
    assert!((midway.unwrap() - 0.30).abs() < 0.001);
    session.alpha = 1.;
    let art = scene.app.world().resource::<ArtAssets>();
    for i in [1, 2] {
        assert!(art.scaffold(3, i, false).is_none());
    }
    let pen = art
        .cultured_sprite(crate::render::FARM_PIGS_ART, Culture::European, 2)
        .unwrap()
        .layers
        .base
        .id();
    scene.snapshot.entities[0].construction = Some(0.84);
    assert_eq!(scene.show(2).site.entities().count(), 0);
    // Until the whole pen has arrived the tilled field stays opaque.
    assert!(scene.alpha(farm.root) > 0.99);
    scene.load(crate::render::FARM_PIGS_ART, 2);
    scene.schedule.run(scene.app.world_mut());
    let world = scene.app.world_mut();
    let overlay = world
        .query_filtered::<&Sprite, (With<crate::crops::CropFade>, Without<Colours>)>()
        .single(world)
        .unwrap();
    assert_eq!(overlay.image.id(), pen);
    assert!((overlay.color.alpha() - 0.5).abs() < 0.01);
    scene.snapshot.entities[0].construction = Some(0.998);
    scene.show(3);
    assert!(scene.alpha(farm.root) < 0.01);
    assert!(scene.app.world().get::<Activity>(farm.root).is_none());
    scene.snapshot.entities[0].construction = None;
    scene.show(4);
    assert_eq!(scene.alpha(farm.root), 1.);
    assert!(scene.app.world().get::<Activity>(farm.root).is_some());
    let world = scene.app.world_mut();
    assert_eq!(
        world
            .query_filtered::<Entity, With<crate::crops::CropFade>>()
            .iter(world)
            .count(),
        1
    );
    assert_eq!(
        scene
            .app
            .world()
            .get::<Sprite>(farm.root)
            .unwrap()
            .image
            .id(),
        pen
    );
    scene.snapshot.entities[0].construction = Some(0.1);
    scene.show(1);
    assert!(scene.app.world().get::<Activity>(farm.root).is_none());
    assert_ne!(
        scene
            .app
            .world()
            .get::<Sprite>(farm.root)
            .unwrap()
            .image
            .id(),
        pen
    );
}

impl Scene {
    fn passenger() -> Self {
        let mut scene = Self::new();
        let world = scene.app.world_mut();
        let server = world.resource::<AssetServer>().clone();
        let kind = UnitType::Infantry;
        world.resource_scope(|world, mut layouts: Mut<Assets<TextureAtlasLayout>>| {
            let mut art = world.resource_mut::<ArtAssets>();
            for era in [1, 2] {
                let need = crate::render::Need::Unit(
                    kind,
                    Culture::European,
                    crate::session::UnitLook::Era(era),
                );
                art.load_now(&[need].into(), &server, &mut layouts);
                for clip in [CitizenAnim::Idle, CitizenAnim::Walk, CitizenAnim::Row] {
                    let layers = art
                        .unit(kind, Culture::European, era)
                        .unwrap()
                        .anim(clip)
                        .layers
                        .clone();
                    art.arrive(&layers);
                }
            }
        });
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(50));
        scene
            .snapshot
            .entities
            .push(scene_piece(ID, ME, EntityType::Unit(kind), 0., 0.));
        scene
    }

    fn beach(&self) -> Vec2 {
        let data = self.app.world().non_send::<SimSession>();
        let map = data.info.as_ref().unwrap().map();
        let range = -map.half()..map.half();
        for z in range.clone() {
            for x in range.clone() {
                let at = Vec2::new(x as f32 + 0.5, z as f32);
                if map.is_land(at.x - 2., at.y)
                    && map.is_land(at.x - 0.1, at.y)
                    && !map.is_land(at.x + 0.1, at.y)
                    && !map.is_land(at.x + 2., at.y)
                {
                    return at;
                }
            }
        }
        panic!("missing coastline")
    }

    fn stand(&mut self, at: Vec2) -> Entity {
        self.snapshot.entities[0].position = [at.x, 0., at.y];
        self.show(self.snapshot.tick + 1).root
    }

    fn transfers(&mut self) -> usize {
        let world = self.app.world_mut();
        world.query::<&passage::Transfer>().iter(world).count()
    }
}

#[test]
fn garrison_exit_starts_in_the_clear_cell_and_finishes_at_the_order_position() {
    let mut scene = Scene::passenger();
    let exit = scene.beach() - Vec2::X * 2.5;
    let door = exit + Vec2::splat(4.);
    scene.snapshot.entities[0].inside = Some(EntityId(200));
    scene.stand(door);
    scene.snapshot.entities[0].inside = None;
    let world = scene.app.world_mut();
    world.non_send_mut::<SimSession>().alpha = 0.2;
    let mut remaining = 0.41;
    for i in 0..5 {
        let root = scene.stand(exit);
        let world = scene.app.world();
        let at = crate::iso::screen_to_grid(
            world.get::<Transform>(root).unwrap().translation.truncate(),
        );
        assert!(at.distance(exit) <= remaining);
        if i == 0 {
            assert_eq!(
                world.get::<CitizenVisual>(root).unwrap().anim,
                CitizenAnim::Walk
            );
            assert!(at.distance(exit) > 0.2);
        }
        remaining = at.distance(exit) + 1e-4;
    }
    assert!(remaining < 0.001);
}

#[test]
fn shore_exchange_pauses_finishes_reverses_and_clears_on_a_seek() {
    let mut scene = Scene::passenger();
    let shore = scene.beach();
    let dry = shore - 0.05 * Vec2::X;
    let wet = shore + 0.05 * Vec2::X;
    let root = scene.stand(dry);
    scene.stand(wet);
    assert_eq!(scene.transfers(), 1);
    let alpha = scene.alpha(root);
    assert!(alpha > 0. && alpha < 0.5);
    scene.app.insert_resource(State::new(GameState::Paused));
    scene.schedule.run(scene.app.world_mut());
    assert_eq!(scene.alpha(root), alpha);
    scene.app.insert_resource(State::new(GameState::InGame));
    // Reverse after the passenger is nearly opaque. The outgoing hull
    // should retire without starting a second transfer in the same frame.
    for _ in 0..4 {
        scene.stand(wet);
    }
    assert!(scene.alpha(root) > 0.9);
    scene.stand(dry);
    assert_eq!(scene.transfers(), 0);
    assert_eq!(scene.alpha(root), 1.);
    scene.stand(wet);
    for _ in 0..6 {
        scene.stand(wet);
    }
    assert_eq!(scene.transfers(), 0);
    assert_eq!(scene.alpha(root), 1.);
    scene.stand(dry);
    assert_eq!(scene.transfers(), 1);
    scene.stand(wet);
    assert_eq!(scene.transfers(), 0);
    assert_eq!(scene.alpha(root), 1.);
    scene.stand(dry);
    assert_eq!(scene.transfers(), 1);
    scene.show(1);
    assert_eq!(scene.transfers(), 0);
    assert_eq!(scene.alpha(root), 1.);
}
