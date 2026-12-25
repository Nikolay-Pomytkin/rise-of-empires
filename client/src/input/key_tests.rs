//! The orders' keys, as the player has set them.

use super::*;
use crate::dev_capture::scene_piece;
use crate::settings::Settings;
use shared::{UnitType, WorldSnapshot};
use std::time::Duration;

const ME: PlayerId = PlayerId::PLAYER_1;
const SOLDIER: EntityId = EntityId(1);

/// The pointer system with a soldier selected.
struct Field(App);

impl Field {
    fn new(changed: &[(Action, KeyCode)]) -> Self {
        let (mut app, ..) = crate::camera::motion_tests::camera_app();
        let mut session = SimSession::default();
        session.start_remote(20, 1, &default(), ME);
        let mut world = WorldSnapshot::new(10);
        let kind = EntityType::Unit(UnitType::Infantry);
        world.entities.push(scene_piece(SOLDIER, ME, kind, 0., 0.));
        session.keyframe(world);
        app.insert_non_send(session)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::render::MoveMarkerQueue>()
            .init_resource::<InputState>()
            .init_resource::<BuildingPlacementState>()
            .init_resource::<SelectionState>()
            .add_systems(Update, handle_pointer);
        let world = app.world_mut();
        world.resource_mut::<SelectionState>().selected = vec![SOLDIER];
        for &(action, key) in changed {
            let mut settings = world.resource_mut::<Settings>();
            settings.keys.choose(action, key).unwrap();
        }
        Self(app)
    }

    /// Hold `key` for so many seconds. The order armed then.
    fn hold(&mut self, key: KeyCode, seconds: f32) -> Option<Armed> {
        let world = self.0.world_mut();
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
        for _ in 0..(seconds / 0.05) as usize {
            let world = self.0.world_mut();
            world
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(50));
            self.0.update();
            let world = self.0.world_mut();
            world.resource_mut::<ButtonInput<KeyCode>>().clear();
        }
        let world = self.0.world_mut();
        world.resource_mut::<ButtonInput<KeyCode>>().release(key);
        world.resource::<InputState>().armed
    }

    fn sent(&mut self) -> Vec<GameCommand> {
        let mut session = self.0.world_mut().non_send_mut::<SimSession>();
        std::mem::take(&mut session.outgoing)
    }
}

#[test]
fn a_tap_arms_an_order_and_holding_a_key_that_pans_does_not() {
    let mut field = Field::new(&[]);
    assert_eq!(field.hold(KeyCode::KeyA, 0.1), Some(Armed::AttackMove));
    assert_eq!(field.hold(KeyCode::KeyA, 0.5), None);
    // Nothing else is on P, however long it is held.
    assert_eq!(field.hold(KeyCode::KeyP, 0.5), Some(Armed::Patrol));
}

#[test]
fn an_order_has_the_key_the_player_gave_it_and_no_other() {
    let mut field = Field::new(&[
        (Action::AttackMove, KeyCode::KeyQ),
        (Action::Patrol, KeyCode::KeyW),
        (Action::Stop, KeyCode::Space),
        (Action::Delete, KeyCode::KeyX),
    ]);
    assert_eq!(field.hold(KeyCode::KeyA, 0.1), None);
    assert_eq!(field.hold(KeyCode::KeyP, 0.1), None);
    for key in [KeyCode::KeyS, KeyCode::Delete, KeyCode::Backspace] {
        field.hold(key, 0.1);
    }
    assert!(field.sent().is_empty());
    // Q doesn't pan, so it can be held; W does.
    assert_eq!(field.hold(KeyCode::KeyQ, 0.5), Some(Armed::AttackMove));
    assert_eq!(field.hold(KeyCode::KeyW, 0.1), Some(Armed::Patrol));
    assert_eq!(field.hold(KeyCode::KeyW, 0.5), None);
    field.hold(KeyCode::Space, 0.1);
    field.hold(KeyCode::KeyX, 0.1);
    let sent = field.sent();
    assert!(
        matches!(
            &sent[..],
            [GameCommand::Stop { .. }, GameCommand::Delete { .. }]
        ),
        "{sent:?}"
    );
}

#[test]
fn tab_does_not_take_the_keys_away_from_the_match() {
    use bevy_egui::{EguiContext, PrimaryEguiContext};
    let mut field = Field::new(&[]);
    field.0.add_systems(PreUpdate, crate::ui::keep_the_keys);
    let world = field.0.world_mut();
    let mut cameras = world.query_filtered::<Entity, With<crate::camera::MainCamera>>();
    let camera = cameras.single(world).unwrap();
    world.entity_mut(camera).insert(PrimaryEguiContext);
    let mut context = world.get_mut::<EguiContext>(camera).unwrap();
    let ctx = context.get_mut().clone();
    // A panel with a button on it, and a line to type in if there is `text`.
    let mut pass = |mut text: Option<&mut String>, key: Option<egui::Key>| {
        let events = key.map(|key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000., 800.),
            )),
            events: events.into_iter().collect(),
            ..default()
        };
        ctx.run_ui(input, |ui| {
            egui::Area::new(egui::Id::new("panel")).show(ui.ctx(), |ui| {
                let _ = ui.button("Train");
                if let Some(text) = &mut text {
                    ui.text_edit_singleline(*text).request_focus();
                }
            });
        })
        .drop_without_applying_deltas();
    };
    pass(None, None);
    pass(None, None);
    assert_eq!(field.hold(KeyCode::KeyP, 0.1), Some(Armed::Patrol));
    // Tab brings egui to the button, which has the keyboard then.
    pass(None, Some(egui::Key::Tab));
    assert!(ctx.egui_wants_keyboard_input());
    assert_eq!(field.hold(KeyCode::KeyA, 0.1), Some(Armed::AttackMove));
    // A line being typed keeps it.
    let mut text = String::new();
    pass(Some(&mut text), None);
    pass(Some(&mut text), None);
    assert_eq!(field.hold(KeyCode::KeyP, 0.1), Some(Armed::AttackMove));
    assert!(ctx.egui_wants_keyboard_input());
}

#[test]
fn panning_down_calls_no_aircraft_home_and_puts_no_raid_away() {
    use super::sorties::tests::{airfield, squadron};
    let mut field = Field::new(&[]);
    // The frame in which a key let go of is seen to be up.
    let let_go = |field: &mut Field| {
        field.0.update();
        let mut input = field.0.world_mut().resource_mut::<InputState>();
        (input.armed.take(), field.sent())
    };
    let arm = |field: &mut Field| {
        field.0.world_mut().resource_mut::<InputState>().armed = Some(Armed::Raid);
    };
    // Soldiers stop as the key goes down, however long it is held.
    field.hold(KeyCode::KeyS, 0.5);
    assert!(matches!(field.sent()[..], [GameCommand::Stop { .. }]));

    let world = field.0.world_mut();
    let mut session = world.non_send_mut::<SimSession>();
    let base = airfield(10, 0.);
    let away = squadron(11, 10, shared::AirPhase::Raiding);
    let snapshot = session.current.as_mut().unwrap();
    snapshot.entities.extend([base, away]);
    world.resource_mut::<SelectionState>().selected = vec![EntityId(10)];
    // The camera is on its way to where the raid is to go.
    arm(&mut field);
    field.hold(KeyCode::KeyS, 0.5);
    let (armed, sent) = let_go(&mut field);
    assert_eq!(armed, Some(Armed::Raid));
    assert!(sent.is_empty(), "{sent:?}");
    // A tap is the order.
    arm(&mut field);
    field.hold(KeyCode::KeyS, 0.1);
    let (armed, sent) = let_go(&mut field);
    assert_eq!(armed, None);
    assert!(
        matches!(&sent[..], [GameCommand::Stop { entities }] if entities == &[EntityId(10)]),
        "{sent:?}"
    );
    // Once, and not again.
    assert!(let_go(&mut field).1.is_empty());
    // With soldiers among them it is theirs, and given at once.
    let world = field.0.world_mut();
    world.resource_mut::<SelectionState>().selected = vec![EntityId(10), SOLDIER];
    field.hold(KeyCode::KeyS, 0.5);
    assert_eq!(field.sent().len(), 1);
    // A key that doesn't pan has nothing else to mean.
    let mut settings = field.0.world_mut().resource_mut::<Settings>();
    settings.keys.choose(Action::Stop, KeyCode::Space).unwrap();
    let world = field.0.world_mut();
    world.resource_mut::<SelectionState>().selected = vec![EntityId(10)];
    field.hold(KeyCode::Space, 0.5);
    assert_eq!(field.sent().len(), 1);
}
