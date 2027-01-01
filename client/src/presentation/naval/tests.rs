use crate::dev_capture::scene_piece;
use crate::presentation::*;
use crate::render::{load_art_assets, Need};
use shared::WorldSnapshot;
use CitizenAnim::*;

/// The real playback path with manually supplied travel and sheet arrivals.
struct Boat {
    world: World,
    root: Entity,
    art: ArtAssets,
    actor: EntitySnapshot,
    snapshot: WorldSnapshot,
    fish: Option<Vec2>,
    water: bool,
}

impl Boat {
    fn new(kind: UnitType, look: UnitLook) -> Self {
        Self::with_clips(kind, look, &[Idle, Walk, Sail, Row, Fish, Attack])
    }

    fn with_clips(kind: UnitType, look: UnitLook, clips: &[CitizenAnim]) -> Self {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<Image>()
            .add_systems(Startup, load_art_assets);
        app.update();
        let world = app.world_mut();
        let mut art = world.remove_resource::<ArtAssets>().unwrap();
        let culture = Culture::European;
        art.load_now(
            &[Need::Unit(kind, culture, look)].into(),
            world.resource(),
            &mut Assets::default(),
        );
        for &clip in clips {
            let layers = art
                .unit(kind, culture, look)
                .unwrap()
                .anim(clip)
                .layers
                .clone();
            art.arrive(&layers);
        }
        let actor = scene_piece(
            EntityId(1),
            PlayerId::PLAYER_1,
            EntityType::Unit(kind),
            0.,
            0.,
        );
        let mut world = World::new();
        let root = spawn_visual(
            &mut world.commands(),
            Some(&art),
            &actor,
            Vec2::ZERO,
            Vec2::ZERO,
            None,
            culture,
            shared::Biome::Temperate,
            None,
            2,
            look,
            None,
            true,
            1.,
            Site::default(),
            0.,
            None,
            false,
        )
        .root;
        world.flush();
        Self {
            world,
            root,
            art,
            actor,
            snapshot: WorldSnapshot::new(1),
            fish: None,
            water: true,
        }
    }

    fn visual(&self) -> &CitizenVisual {
        self.world.get::<CitizenVisual>(self.root).unwrap()
    }

    fn advance(&mut self, delta: Vec2, dt: f32) -> (CitizenAnim, usize, usize) {
        let mut query = self
            .world
            .query::<(&mut CitizenVisual, &mut Sprite, &mut Anchor)>();
        let (mut visual, sprite, anchor) = query.get_mut(&mut self.world, self.root).unwrap();
        let at = visual.last_grid + delta;
        let mut session = SimSession {
            previous: Some(WorldSnapshot::new(0)),
            ..default()
        };
        session
            .naval_fire
            .observe(&self.snapshot, session.previous.as_ref());
        let view = strikes::View {
            session: &session,
            current: &self.snapshot,
            fog: None,
            viewer: PlayerId::PLAYER_1,
        };
        animate_citizen(
            &mut visual,
            (sprite, anchor),
            &self.art,
            &self.actor,
            (at, self.water, self.fish, &view, true),
            Idle,
            None,
            dt,
        );
        let sprite = self.world.get::<Sprite>(self.root).unwrap();
        let sheet = self.visual().sheet(&self.art).unwrap();
        assert_eq!(sprite.image, sheet.layers.base);
        let cell = sprite.texture_atlas.as_ref().unwrap().index;
        assert_eq!(cell / sheet.frames, self.visual().direction);
        (self.visual().anim, cell / sheet.frames, cell % sheet.frames)
    }
}

#[test]
fn a_galley_crosses_the_seam_in_both_directions_without_delaying_travel() {
    for fps in [30, 60, 120] {
        let mut boat = Boat::new(UnitType::Warship, 2.into());
        let dt = 1. / fps as f32;
        let east = Vec2::new(1.5, -1.5) * dt;
        let north = Vec2::splat(1.5 * dt);
        for _ in 0..fps / 5 {
            boat.advance(east, dt);
        }
        for (step, expected) in [(north, [14, 15, 0, 1, 2]), (east, [2, 1, 0, 15, 14])] {
            let mut rows = vec![boat.visual().direction];
            for _ in 0..fps / 5 {
                let at = boat.visual().last_grid;
                let pose = boat.advance(step, dt);
                assert_eq!(pose.0, Sail);
                assert_eq!(boat.visual().last_grid, at + step);
                assert_eq!(boat.advance(Vec2::ZERO, 0.), pose);
                rows.push(pose.1);
            }
            rows.dedup();
            assert_eq!(rows, expected);
        }
        assert_eq!(boat.advance(Vec2::ZERO, 0.2).0, Idle);
        assert_eq!(boat.visual().direction, 7);
    }
}

#[test]
fn a_change_of_course_interrupts_the_turn_even_on_a_slow_frame() {
    let mut boat = Boat::new(UnitType::HeavyWarship, 2.into());
    // Starts along -z, row 12 on the fine sailing sheet.
    let mut rows = Vec::new();
    for step in [Vec2::X, Vec2::NEG_Y] {
        for _ in 0..4 {
            rows.push(boat.advance(step * 0.1, 0.12).1);
        }
    }
    rows.dedup();
    assert_eq!(rows, [13, 14, 15, 14, 13, 12]);
}

#[test]
fn passengers_finish_the_pull_float_and_resume_or_disembark() {
    for kind in [UnitType::Infantry, UnitType::Catapult] {
        let rest = 13;
        let mut boat = Boat::new(kind, 2.into());
        let step = Vec2::NEG_Y * 0.1;
        let dt = 0.05;
        let still = boat.advance(Vec2::ZERO, dt);
        assert_eq!(still, (Row, 6, rest));
        for _ in 0..10 {
            boat.advance(step, dt);
        }
        let mut frame = boat.advance(Vec2::ZERO, dt).2;
        assert!(frame < rest);
        for _ in 0..8 {
            let next = boat.advance(Vec2::ZERO, dt);
            assert_eq!(next.0, Row);
            assert!(next.2 >= frame);
            frame = next.2;
        }
        let stopped = boat.visual().last_grid;
        let mut heights = Vec::new();
        for _ in 0..60 {
            assert_eq!(boat.advance(Vec2::ZERO, dt), still);
            assert!(boat.visual().afloat());
            assert_eq!(boat.visual().last_grid, stopped);
            let pivot = *boat.world.get::<Anchor>(boat.root).unwrap();
            assert_eq!(boat.advance(Vec2::ZERO, 0.), still);
            assert_eq!(*boat.world.get::<Anchor>(boat.root).unwrap(), pivot);
            if !heights.contains(&pivot) {
                heights.push(pivot);
            }
        }
        assert_eq!(heights.len(), 5);
        assert_eq!(boat.advance(Vec2::splat(0.0001), dt), still);
        boat.advance(step, dt);
        assert_eq!(boat.visual().still_for, 0.);
        assert_ne!(boat.advance(step, 0.1).2, frame);
        boat.water = false;
        assert_eq!(boat.advance(step, dt).0, Walk);
        assert!(!boat.visual().afloat());
    }
}

#[test]
fn modern_guns_cross_on_loaded_ferries_in_every_heading() {
    use shared::SignatureArt::{Type63, K9};
    use UnitLook::{Era, Signature};
    use UnitType::{Catapult, Trebuchet};

    for (kind, look) in [
        (Catapult, Era(4)),
        (Trebuchet, Era(4)),
        (Catapult, Signature(Type63)),
        (Trebuchet, Signature(K9)),
    ] {
        let mut boat = Boat::with_clips(kind, look, &[Idle, Walk]);
        let row = boat.visual().looks(&boat.art).unwrap().anim(Row);
        assert!(!row.here && row.layers.team.is_some() && row.layers.silhouette.is_some());
        let layers = row.layers.clone();
        boat.art.arrive(&layers);
        assert_eq!(boat.advance(Vec2::ZERO, 0.05), (Row, 6, 13));
        for direction in 0..8 {
            let step = Vec2::from_angle(locomotion::heading_from_index(direction, 8)) * 0.025;
            // Let the hull turn onto the new course.
            for _ in 0..14 {
                boat.advance(step, 1. / 60.);
            }
            let mut seen = [false; 18];
            // One 0.8 second crossing cycle at 60 fps.
            for _ in 0..48 {
                let (clip, heading, frame) = boat.advance(step, 1. / 60.);
                assert_eq!((clip, heading), (Row, direction));
                seen[frame] = true;
            }
            assert!(seen.into_iter().all(|pose| pose), "{kind:?} {look:?}");
        }
        boat.water = false;
        assert_eq!(boat.advance(Vec2::X * 0.1, 0.05).0, Walk);
    }
}

#[test]
fn a_late_boat_sheet_discards_the_borrowed_land_clock_at_anchor() {
    for kind in [UnitType::Infantry, UnitType::Merchant] {
        let mut boat = Boat::with_clips(kind, 2.into(), &[Idle, Walk]);
        for _ in 0..24 {
            boat.advance(Vec2::ZERO, 0.05);
        }
        let sheet = boat.visual().looks(&boat.art).unwrap().anim(Row);
        let rest = sheet.frames * 3 / 4;
        let layers = sheet.layers.clone();
        boat.art.arrive(&layers);
        assert_eq!(boat.advance(Vec2::ZERO, 0.05).2, rest);
        assert_eq!(boat.advance(Vec2::NEG_Y * 0.1, 1. / 60.).2, rest);
    }
}

#[test]
fn casting_nets_and_firing_take_over_immediately() {
    let mut fishing = Boat::new(UnitType::FishingBoat, 2.into());
    assert_eq!(fishing.advance(Vec2::X * 0.1, 0.05).0, Sail);
    fishing.fish = Some(Vec2::Y);
    assert_eq!(fishing.advance(Vec2::ZERO, 0.05).0, Fish);

    let mut ship = Boat::new(
        UnitType::Warship,
        UnitLook::Signature(shared::SignatureArt::TurtleShip),
    );
    ship.advance(Vec2::NEG_Y * 0.1, 0.05);
    ship.actor.combat = Some(shared::CombatState {
        target: EntityId(2),
        in_range: true,
        strikes: 1,
    });
    ship.snapshot.entities.push(scene_piece(
        EntityId(2),
        PlayerId::PLAYER_2,
        EntityType::Unit(UnitType::Warship),
        0.,
        2.,
    ));
    // Even after a slow frame, start at the flash and then play at 24 FPS.
    assert_eq!(ship.advance(Vec2::ZERO, 0.1), (Attack, 2, 0));
    assert_eq!(ship.advance(Vec2::ZERO, 0.05), (Attack, 2, 1));
    assert_eq!(ship.advance(Vec2::ZERO, 0.05), (Attack, 2, 2));
}

#[test]
fn a_battleship_finishes_its_salvo_once_even_if_the_target_disappears() {
    let mut ship = Boat::new(
        UnitType::HeavyWarship,
        UnitLook::Signature(shared::SignatureArt::Yamato),
    );
    let dt = 1. / 15.;
    let fight = shared::CombatState {
        target: EntityId(2),
        in_range: true,
        strikes: 1,
    };
    ship.snapshot.entities.push(scene_piece(
        fight.target,
        PlayerId(2),
        EntityType::Unit(UnitType::Warship),
        0.,
        2.,
    ));
    ship.actor.combat = Some(fight);
    assert_eq!(ship.advance(Vec2::ZERO, dt), (Attack, 2, 0));
    ship.actor.combat = None;
    assert_eq!(ship.advance(Vec2::ZERO, dt), (Attack, 2, 1));
    // At 15 fps the next update spans poses two and three.
    assert_eq!(ship.advance(Vec2::ZERO, dt), (Attack, 2, 2));
    assert_eq!(ship.advance(Vec2::ZERO, dt), (Attack, 2, 4));
    for _ in 0..9 {
        ship.advance(Vec2::ZERO, dt);
    }
    ship.actor.combat = Some(fight);
    assert_eq!(ship.advance(Vec2::ZERO, dt).0, Idle);
    ship.actor.combat.as_mut().unwrap().strikes += 1;
    assert_eq!(ship.advance(Vec2::ZERO, dt), (Attack, 2, 0));
}

#[test]
fn churruca_fires_its_bow_gun_only_at_the_confirmed_surface_target() {
    let mut ship = Boat::new(
        UnitType::Warship,
        UnitLook::Signature(shared::SignatureArt::Churruca),
    );
    let plane = EntityId(2);
    let land = EntityId(3);
    ship.actor.combat = Some(shared::CombatState {
        target: plane,
        in_range: true,
        strikes: 9,
    });
    ship.snapshot.entities = vec![
        ship.actor.clone(),
        scene_piece(
            plane,
            PlayerId(2),
            EntityType::Unit(UnitType::Squadron),
            3.,
            0.,
        ),
        scene_piece(
            land,
            PlayerId(2),
            EntityType::Building(BuildingType::University),
            0.,
            5.,
        ),
    ];
    let burst = shared::NavalShot {
        ship: ship.actor.id,
        target: plane,
        flak: true,
    };
    let shell = shared::NavalShot {
        target: land,
        flak: false,
        ..burst
    };
    ship.snapshot.naval_fire = vec![burst];
    assert_ne!(ship.advance(Vec2::ZERO, 0.2).0, Attack);
    ship.snapshot.naval_fire = vec![shell, burst];
    assert_eq!(ship.advance(Vec2::ZERO, 0.05), (Attack, 2, 0));
    ship.actor.combat.as_mut().unwrap().strikes += 1;
    ship.snapshot.naval_fire = vec![burst];
    assert_eq!(ship.advance(Vec2::ZERO, 0.1), (Attack, 2, 2));
    ship.snapshot.naval_fire.clear();
    for _ in 0..8 {
        ship.advance(Vec2::ZERO, 0.1);
    }
    assert_eq!(ship.advance(Vec2::ZERO, 0.1).0, Idle);
}

#[test]
fn a_galley_with_only_its_sailing_sheet_waits_with_oars_up() {
    let mut boat = Boat::with_clips(UnitType::Warship, 2.into(), &[Sail]);
    boat.advance(Vec2::NEG_Y * 0.1, 0.05);
    let pose = boat.advance(Vec2::ZERO, 0.2);
    assert_eq!(pose, (Idle, 12, 9));
    for _ in 0..12 {
        assert_eq!(boat.advance(Vec2::ZERO, 0.1), pose);
    }
    assert_eq!(boat.advance(Vec2::NEG_Y * 0.1, 0.05).0, Sail);
}
