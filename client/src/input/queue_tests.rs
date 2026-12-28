//! What Shift does to the orders a player gives with the pointer.

use super::*;
use crate::dev_capture::{scene_piece, scene_player};
use crate::iso::grid_to_screen;
use shared::{MapKind, ResourceType, SkirmishSetup, UnitOrder, UnitType, WorldSnapshot};
use std::time::Duration;

const ME: PlayerId = PlayerId::PLAYER_1;
const CITIZEN: EntityId = EntityId(2);
const SOLDIER: EntityId = EntityId(3);
const FOE: EntityId = EntityId(4);

/// The pointer system over a small town, in a match a server runs: what is
/// ordered is what would be sent to it.
struct Field {
    app: App,
    window: Entity,
}

impl Field {
    fn new(selected: EntityId) -> Self {
        let (mut app, window, _) = crate::camera::motion_tests::camera_app();
        let mut session = SimSession::default();
        let setup = SkirmishSetup {
            map: MapKind::Open,
            ..default()
        };
        session.start_remote(20, 1, &setup, ME);
        let mut world = WorldSnapshot::new(10);
        let mut player = scene_player(ME, "classical_age");
        for resource in ResourceType::ALL {
            player.resources.set(resource, 5000);
        }
        world.players.push(player);
        let unit = EntityType::Unit;
        for (id, owner, kind, x, z) in [
            (
                EntityId(1),
                ME,
                EntityType::Building(BuildingType::TownCenter),
                0.,
                0.,
            ),
            (CITIZEN, ME, unit(UnitType::Citizen), 4., 4.),
            (SOLDIER, ME, unit(UnitType::Infantry), 5., 4.),
            (FOE, PlayerId::PLAYER_2, unit(UnitType::Infantry), 8., 0.),
        ] {
            world.entities.push(scene_piece(id, owner, kind, x, z));
        }
        app.world_mut().spawn((
            SimVisual {
                sim_id: FOE,
                kind: unit(UnitType::Infantry),
                revealed: true,
                pick: Rect::from_center_size(Vec2::ZERO, Vec2::splat(24.)),
                occludes: false,
            },
            Transform::from_translation(grid_to_screen(8., 0.).extend(0.)),
        ));
        session.keyframe(world);
        app.insert_non_send(session)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::render::MoveMarkerQueue>()
            .init_resource::<InputState>()
            .init_resource::<BuildingPlacementState>()
            .init_resource::<SelectionState>()
            .add_systems(Update, handle_pointer);
        app.world_mut().resource_mut::<SelectionState>().selected = vec![selected];
        Self { app, window }
    }

    fn frame(&mut self, press: Option<(MouseButton, bool)>) {
        let world = self.app.world_mut();
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.clear();
        match press {
            Some((button, true)) => mouse.press(button),
            Some((button, false)) => mouse.release(button),
            None => {}
        }
        world
            .resource_mut::<Time>()
            .advance_by(Duration::from_millis(20));
        self.app.update();
        let world = self.app.world_mut();
        world.resource_mut::<ButtonInput<KeyCode>>().clear();
    }

    fn point(&mut self, x: f32, z: f32) {
        let at = grid_to_screen(x, z);
        self.app
            .world_mut()
            .get_mut::<Window>(self.window)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(500. + at.x, 400. - at.y)));
        self.frame(None);
    }

    /// Click at a place on the grid. The orders it gave.
    fn click(&mut self, button: MouseButton, x: f32, z: f32) -> Vec<GameCommand> {
        self.point(x, z);
        self.frame(Some((button, true)));
        self.frame(Some((button, false)));
        self.sent()
    }

    fn sent(&mut self) -> Vec<GameCommand> {
        let mut session = self.app.world_mut().non_send_mut::<SimSession>();
        std::mem::take(&mut session.outgoing)
    }

    fn shift(&mut self, held: bool) {
        let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        if held {
            keys.press(KeyCode::ShiftLeft);
        } else {
            keys.release(KeyCode::ShiftLeft);
        }
        self.frame(None);
    }

    fn selected(&self) -> Vec<EntityId> {
        self.app
            .world()
            .resource::<SelectionState>()
            .selected
            .clone()
    }

    fn placing(&mut self) -> &mut Option<BuildingType> {
        let placement = self
            .app
            .world_mut()
            .resource_mut::<BuildingPlacementState>();
        &mut placement.into_inner().placing
    }

    fn armed(&mut self) -> &mut Option<Armed> {
        let input = self.app.world_mut().resource_mut::<InputState>();
        &mut input.into_inner().armed
    }

    /// Tiles on the screen where a farm may go, well apart.
    fn sites(&self) -> Vec<IVec2> {
        let session = self.app.world().non_send::<SimSession>();
        let fits = |tile: IVec2| {
            let step = tile * shared::GRID_STEPS;
            crate::render::placement_problem(session, ME, BuildingType::Farm, step, None).is_none()
        };
        let mut sites: Vec<IVec2> = Vec::new();
        for at in (-7..=7).flat_map(|x| (-7..=7).map(move |z| IVec2::new(x, z))) {
            let apart = |other: &IVec2| (at - *other).abs().max_element() > 4;
            if sites.iter().all(apart) && fits(at) {
                sites.push(at);
            }
        }
        assert!(sites.len() >= 3, "{sites:?}");
        sites
    }
}

/// The one order given: for whom it waits and what it is.
#[track_caller]
fn waits(sent: &[GameCommand]) -> (&[EntityId], UnitOrder) {
    match sent {
        [GameCommand::Queue { units, order }] => (units, *order),
        other => panic!("not one order that waits: {other:?}"),
    }
}

#[test]
fn shift_adds_an_order_to_those_before_it() {
    use MouseButton::Right;
    let mut field = Field::new(SOLDIER);
    assert!(matches!(
        field.click(Right, 2., 6.)[..],
        [GameCommand::Move { .. }]
    ));
    field.shift(true);
    let sent = field.click(Right, 6., 6.);
    let (units, order) = waits(&sent);
    assert_eq!(units, [SOLDIER]);
    let [x, z] = order.place().expect("a move");
    assert!(Vec2::new(x, z).distance(Vec2::new(6., 6.)) < 0.05);
    let sent = field.click(Right, 8., 0.);
    assert_eq!(waits(&sent), (&[SOLDIER][..], UnitOrder::Attack(FOE)));
    // The press says so, however soon Shift is let go after it.
    field.point(2., 6.);
    field.frame(Some((Right, true)));
    field.shift(false);
    field.frame(Some((Right, false)));
    assert!(matches!(waits(&field.sent()).1, UnitOrder::Move { .. }));
    assert!(matches!(
        field.click(Right, 8., 0.)[..],
        [GameCommand::Attack { .. }]
    ));
}

#[test]
fn with_shift_a_line_is_drawn_up_after_the_rest() {
    let mut field = Field::new(SOLDIER);
    field.shift(true);
    field.point(4., 4.);
    field.frame(Some((MouseButton::Right, true)));
    field.point(6., 4.);
    field.frame(Some((MouseButton::Right, false)));
    let sent = field.sent();
    let UnitOrder::Move {
        facing: Some([x, z]),
        ..
    } = waits(&sent).1
    else {
        panic!("no line: {sent:?}");
    };
    assert!(Vec2::new(x, z).distance(Vec2::X) < 0.05);
}

#[test]
fn an_armed_order_stays_in_hand_until_shift_is_let_go() {
    let mut field = Field::new(SOLDIER);
    for armed in [Armed::AttackMove, Armed::Patrol] {
        *field.armed() = Some(armed);
        field.shift(true);
        for x in [2., 4.] {
            let sent = field.click(MouseButton::Left, x, 6.);
            let order = waits(&sent).1;
            let expected = match armed {
                Armed::AttackMove => matches!(order, UnitOrder::AttackMove { .. }),
                Armed::Patrol => matches!(order, UnitOrder::Patrol { .. }),
                Armed::Raid | Armed::Cover => false,
            };
            assert!(expected, "{armed:?}: {order:?}");
            assert_eq!(*field.armed(), Some(armed));
        }
        assert_eq!(field.selected(), [SOLDIER]);
        field.shift(false);
        assert_eq!(*field.armed(), None);
    }
    // Without Shift it is given once, and replaces the rest.
    *field.armed() = Some(Armed::AttackMove);
    assert!(matches!(
        field.click(MouseButton::Left, 2., 6.)[..],
        [GameCommand::AttackMove { .. }]
    ));
    assert_eq!(*field.armed(), None);
}

#[test]
fn only_placement_clicks_count_and_the_preview_never_does() {
    use crate::telemetry::Telemetry;
    use protocol::telemetry::PlacementOutcome::{Issued, Occupied};
    let mut field = Field::new(CITIZEN);
    field.app.insert_resource(Telemetry::test_match());
    for building in [BuildingType::LumberCamp, BuildingType::Mine] {
        *field.placing() = Some(building);
        for _ in 0..20 {
            field.point(0., 0.);
        }
        assert!(field.click(MouseButton::Left, 0., 0.).is_empty());
    }
    let site = field.sites()[0];
    *field.placing() = Some(BuildingType::Farm);
    assert_eq!(
        field
            .click(MouseButton::Left, site.x as f32, site.y as f32)
            .len(),
        1
    );
    field
        .app
        .world_mut()
        .resource_mut::<crate::settings::Settings>()
        .share_usage = false;
    *field.placing() = Some(BuildingType::Mine);
    assert!(field.click(MouseButton::Left, 0., 0.).is_empty());
    let sample = field
        .app
        .world()
        .resource::<Telemetry>()
        .test_interactions();
    assert_eq!(sample.lumber_camp, [(Occupied, 1)].into());
    assert_eq!(sample.mine, [(Occupied, 1)].into());
    assert_eq!(sample.other, [(Issued, 1)].into());
}

#[test]
fn a_building_stays_in_hand_until_shift_is_let_go() {
    use BuildingType::{Farm, Granary};
    let mut field = Field::new(CITIZEN);
    let sites = field.sites();
    *field.placing() = Some(Farm);
    field.shift(true);
    for site in &sites[..2] {
        let sent = field.click(MouseButton::Left, site.x as f32, site.y as f32);
        let (units, order) = waits(&sent);
        assert_eq!(units, [CITIZEN]);
        let expected = UnitOrder::Build {
            building_type: Farm,
            grid_x: shared::tile_grid_step(site.x),
            grid_z: shared::tile_grid_step(site.y),
        };
        assert_eq!(order, expected);
        // Neither the building nor its builder is let go of.
        assert_eq!(*field.placing(), Some(Farm));
        assert_eq!(field.selected(), [CITIZEN]);
    }
    field.shift(false);
    assert_eq!(*field.placing(), None);
    assert_eq!(field.selected(), [CITIZEN]);

    // Another taken up meanwhile, and not laid yet, stays.
    *field.placing() = Some(Farm);
    field.shift(true);
    field.click(MouseButton::Left, sites[0].x as f32, sites[0].y as f32);
    *field.placing() = Some(Granary);
    field.shift(false);
    assert_eq!(*field.placing(), Some(Granary));

    // Without Shift: one, at once.
    *field.placing() = Some(Farm);
    let sent = field.click(MouseButton::Left, sites[2].x as f32, sites[2].y as f32);
    assert!(matches!(sent[..], [GameCommand::Build { .. }]));
    assert_eq!(*field.placing(), None);
}

#[test]
fn a_unit_with_a_full_queue_is_not_asked_and_the_player_hears_why() {
    use crate::telemetry::Telemetry;
    use protocol::telemetry::PlacementOutcome::QueueFull;
    let mut field = Field::new(CITIZEN);
    field.app.insert_resource(Telemetry::test_match());
    let site = field.sites()[0];
    let order = UnitOrder::Work(EntityId(1));
    let mut session = field.app.world_mut().non_send_mut::<SimSession>();
    let world = session.current.as_mut().unwrap();
    world.waiting.push(shared::WaitingOrders {
        unit: CITIZEN,
        orders: vec![order; shared::MOST_WAITING],
    });
    *field.placing() = Some(BuildingType::Farm);
    field.shift(true);
    let sent = field.click(MouseButton::Left, site.x as f32, site.y as f32);
    assert!(sent.is_empty(), "{sent:?}");
    let session = field.app.world().non_send::<SimSession>();
    assert_eq!(session.feedback.said(), Some("Too many orders waiting"));
    assert_eq!(
        field
            .app
            .world()
            .resource::<Telemetry>()
            .test_interactions()
            .other,
        [(QueueFull, 1)].into()
    );
    // What replaces them all goes through.
    field.shift(false);
    *field.placing() = Some(BuildingType::Farm);
    let sent = field.click(MouseButton::Left, site.x as f32, site.y as f32);
    assert!(matches!(sent[..], [GameCommand::Build { .. }]));
}

/// An airfield with two squadrons ready, selected, and a rival's oil well.
fn airfield_in(field: &mut Field) {
    use super::sorties::tests::{airfield, squadron};
    let mut session = field.app.world_mut().non_send_mut::<SimSession>();
    let world = session.current.as_mut().unwrap();
    let well = EntityType::Building(BuildingType::OilWell);
    world.entities = vec![
        airfield(1, 0.),
        squadron(2, 1, shared::AirPhase::Ready),
        squadron(3, 1, shared::AirPhase::Ready),
        scene_piece(FOE, PlayerId::PLAYER_2, well, 8., 0.),
    ];
    let mut selection = field.app.world_mut().resource_mut::<SelectionState>();
    selection.selected = vec![EntityId(1)];
}

#[test]
fn a_raid_stays_in_hand_only_until_shift_is_let_go() {
    use MouseButton::Left;
    let mut field = Field::new(SOLDIER);
    airfield_in(&mut field);
    *field.armed() = Some(Armed::Raid);
    field.shift(true);
    for _ in 0..2 {
        assert!(matches!(
            field.click(Left, 8., 0.)[..],
            [GameCommand::Raid {
                squadrons: Some(1),
                ..
            }]
        ));
        assert_eq!(*field.armed(), Some(Armed::Raid));
    }
    // The next click is to select something, and sends nobody.
    field.shift(false);
    assert_eq!(*field.armed(), None);
    assert!(field.click(Left, 8., 0.).is_empty());
    // One that wasn't given yet waits for its place, Shift or not.
    airfield_in(&mut field);
    *field.armed() = Some(Armed::Raid);
    field.shift(true);
    field.shift(false);
    assert_eq!(*field.armed(), Some(Armed::Raid));
    assert!(matches!(
        field.click(Left, 8., 0.)[..],
        [GameCommand::Raid {
            squadrons: None,
            ..
        }]
    ));
    assert_eq!(*field.armed(), None);
}

#[test]
fn shift_sends_one_squadron_with_either_button() {
    use MouseButton::Right;
    let mut field = Field::new(SOLDIER);
    airfield_in(&mut field);
    for shift in [false, true] {
        field.shift(shift);
        let sent = field.click(Right, 8., 0.);
        let [GameCommand::Raid { squadrons, .. }] = sent[..] else {
            panic!("no raid: {sent:?}");
        };
        assert_eq!(squadrons, shift.then_some(1));
    }
}

#[test]
fn missile_clicks_mark_only_and_cancel_on_changed_orders_or_selection() {
    let id = EntityId(1);
    let mut field = Field::new(id);
    let aim = MissileAim {
        silo: id,
        target: None,
        final_shot: false,
    };
    {
        let mut session = field.app.world_mut().non_send_mut::<SimSession>();
        let world = session.current.as_mut().unwrap();
        world.entities[0].entity_type = EntityType::Building(BuildingType::MissileSilo);
        world.missiles.silos.push(shared::Silo {
            id,
            owner: ME,
            state: shared::SiloState::Preparing { ready_at: 1 },
        });
    }
    let mut fog = crate::fog::FogOfWar::new(16, default(), default());
    assert_eq!(missile_tile(Vec2::ZERO, Some(&fog)), None);
    fog.reveal_all = true;
    field.app.insert_resource(fog);
    field.app.world_mut().resource_mut::<InputState>().missile = Some(aim);
    field.shift(true);
    for _ in 0..2 {
        assert!(field.click(MouseButton::Left, 2., 3.).is_empty());
        let input = field.app.world().resource::<InputState>();
        assert_eq!(input.missile.unwrap().target, Some((2, 3)));
    }
    assert!(field.click(MouseButton::Right, 2., 3.).is_empty());
    assert!(field.app.world().resource::<InputState>().missile.is_none());
    field.app.world_mut().resource_mut::<InputState>().missile = Some(aim);
    field
        .app
        .world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    field.frame(None);
    assert!(field.app.world().resource::<InputState>().missile.is_none());
    field.app.world_mut().resource_mut::<InputState>().missile = Some(aim);
    field
        .app
        .world_mut()
        .non_send_mut::<SimSession>()
        .current
        .as_mut()
        .unwrap()
        .missiles
        .fired = 4;
    field.frame(None);
    assert!(field.app.world().resource::<InputState>().missile.is_none());
    field.app.world_mut().resource_mut::<InputState>().missile = Some(MissileAim {
        final_shot: true,
        ..aim
    });
    field
        .app
        .world_mut()
        .resource_mut::<SelectionState>()
        .selected
        .clear();
    field.frame(None);
    assert!(field.app.world().resource::<InputState>().missile.is_none());
    assert!(field.sent().is_empty());
}
