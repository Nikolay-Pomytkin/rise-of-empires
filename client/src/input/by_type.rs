//! Every unit of a kind at once: a double-click on one of the player's own
//! units selects all of its kind in view, and so does Ctrl (or ⌘) and a
//! click. With Shift they join the selection.
//!
//! In view is what the player could click: in the window and not under a
//! panel. A kind is what the selection box calls one ([`shown_as`]), so a
//! scholar let out of its university isn't taken for a citizen.
//!
//! A building is only ever selected by itself. The menu trains and researches
//! for one building, so taking every barracks in view would put away the menu
//! of the one that was clicked.

use super::*;
use crate::control_groups::DOUBLE_TAP_SECONDS;
use crate::ui::shown_as;

/// The clicks on the player's own units, to tell a double-click by.
#[derive(Default)]
pub(super) struct Clicks {
    last: Option<UnitClick>,
}

#[derive(Clone, Copy)]
struct UnitClick {
    unit: EntityId,
    screen: Vec2,
    /// Seconds since startup.
    at: f64,
}

impl Clicks {
    /// Note a click at `screen`, on `unit` if it was on one of the player's
    /// own. If it is the second of a double-click, the unit that one is for:
    /// it goes by the place, not by who is there now, since a unit on the
    /// march has walked on and the click was still meant for it.
    pub fn note(&mut self, unit: Option<EntityId>, screen: Vec2, now: f64) -> Option<EntityId> {
        let twice = self
            .last
            .filter(|last| now - last.at <= DOUBLE_TAP_SECONDS)
            .filter(|last| screen.distance(last.screen) <= DRAG_THRESHOLD)
            .map(|last| last.unit);
        // A third click is as good as the second.
        self.last = twice.or(unit).map(|unit| UnitClick {
            unit,
            screen,
            at: now,
        });
        twice
    }

    /// The next click starts over.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

/// Every unit whose middle the player can see: in the window, and not under
/// a panel.
pub(super) fn in_view(
    visuals: &Query<(&SimVisual, &Transform)>,
    camera: &Camera,
    camera_transform: &GlobalTransform,
    window: &Window,
    ctx: Option<&egui::Context>,
) -> Vec<EntityId> {
    let shown = |visual: &SimVisual, transform: &Transform| {
        let middle = visual.pick_center(transform.translation.truncate());
        camera
            .world_to_viewport(camera_transform, middle.extend(0.0))
            .is_ok_and(|at| {
                let at = at / window.size();
                Rect::from_corners(Vec2::ZERO, Vec2::ONE).contains(at)
                    && !ctx.is_some_and(|ctx| crate::ui::covers(ctx, at))
            })
    };
    visuals
        .iter()
        .filter(|(visual, _)| matches!(visual.kind, EntityType::Unit(_)))
        .filter(|(visual, transform)| shown(visual, transform))
        .map(|(visual, _)| visual.sim_id)
        .collect()
}

/// What kind of unit `id` is, if it is a unit of `player`'s.
pub(super) fn kind_of(
    snapshot: Option<&shared::WorldSnapshot>,
    id: EntityId,
    player: PlayerId,
) -> Option<EntityType> {
    let entity = lookup(snapshot?, id).filter(|entity| entity.owner == Some(player))?;
    matches!(entity.entity_type, EntityType::Unit(_)).then(|| shown_as(entity))
}

/// The units of `player`'s among `in_view` that are the same kind as `unit`,
/// in id order, and `unit` itself wherever it is: only part of it may be in
/// the window. Nothing if `unit` isn't one of theirs.
pub(super) fn like(
    snapshot: Option<&shared::WorldSnapshot>,
    unit: EntityId,
    mut in_view: Vec<EntityId>,
    player: PlayerId,
) -> Vec<EntityId> {
    let Some(kind) = kind_of(snapshot, unit, player) else {
        return Vec::new();
    };
    in_view.push(unit);
    in_view.retain(|&id| kind_of(snapshot, id, player) == Some(kind));
    in_view.sort();
    in_view.dedup();
    in_view
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control_groups::SET_KEYS;
    use crate::dev_capture::scene_piece;
    use bevy_egui::{EguiContext, PrimaryEguiContext};
    use shared::{UnitType, WorldSnapshot};
    use std::time::Duration;

    const ME: PlayerId = PlayerId::PLAYER_1;
    const FOOT: EntityType = EntityType::Unit(UnitType::Infantry);
    const BOW: EntityType = EntityType::Unit(UnitType::Archer);
    const BARRACKS: EntityType = EntityType::Building(BuildingType::Barracks);

    fn ids(list: &[u64]) -> Vec<EntityId> {
        list.iter().map(|&id| EntityId(id)).collect()
    }

    #[test]
    fn a_scholar_let_out_is_not_one_of_the_citizens() {
        let citizen = EntityType::Unit(UnitType::Citizen);
        let mut world = WorldSnapshot::new(1);
        for id in 1..=4 {
            world
                .entities
                .push(scene_piece(EntityId(id), ME, citizen, 0., 0.));
        }
        for scholar in [1, 3] {
            world.entities[scholar].vocation = Some(UnitType::Scholar);
        }
        let all = ids(&[4, 3, 2, 1]);
        let like = |id| like(Some(&world), EntityId(id), all.clone(), ME);
        assert_eq!(like(1), ids(&[1, 3]));
        assert_eq!(like(4), ids(&[2, 4]));
    }

    /// The pointer system over a 1000 × 800 window, with a panel along the
    /// bottom, and these on the map, by where they are on the screen:
    /// - soldiers 1, 2 and 3 of the player's, and 4 past the right edge, 5
    ///   under the panel and 6 with only an arm in the window
    /// - an archer 7, a rival's soldier 8, barracks 9 and 10
    struct Field {
        app: App,
        window: Entity,
        ctx: egui::Context,
    }

    impl Field {
        fn new() -> Self {
            let (mut app, window, camera) = crate::camera::motion_tests::camera_app();
            let mut session = SimSession::default();
            session.start_remote(20, 1, &default(), ME);
            let mut world = WorldSnapshot::new(10);
            for (id, owner, kind, x, y) in [
                (1, ME, FOOT, 300., 300.),
                (2, ME, FOOT, 500., 200.),
                (3, ME, FOOT, 700., 500.),
                (4, ME, FOOT, 1100., 300.),
                (5, ME, FOOT, 500., 760.),
                (6, ME, FOOT, -4., 400.),
                (7, ME, BOW, 340., 300.),
                (8, PlayerId::PLAYER_2, FOOT, 380., 300.),
                (9, ME, BARRACKS, 200., 100.),
                (10, ME, BARRACKS, 800., 100.),
            ] {
                let id = EntityId(id);
                world.entities.push(scene_piece(id, owner, kind, 0., 0.));
                app.world_mut().spawn((
                    SimVisual {
                        sim_id: id,
                        kind,
                        revealed: true,
                        pick: Rect::from_center_size(Vec2::ZERO, Vec2::splat(24.)),
                        occludes: false,
                    },
                    Transform::from_xyz(x - 500., 400. - y, 0.),
                ));
            }
            session.keyframe(world);
            app.insert_non_send(session)
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<crate::render::MatchArtLoading>()
                .init_resource::<crate::render::MoveMarkerQueue>()
                .init_resource::<InputState>()
                .init_resource::<BuildingPlacementState>()
                .init_resource::<SelectionState>()
                .add_systems(Update, handle_pointer);
            app.world_mut()
                .entity_mut(camera)
                .insert(PrimaryEguiContext);
            let ctx = app
                .world_mut()
                .get_mut::<EguiContext>(camera)
                .unwrap()
                .get_mut()
                .clone();
            Self { app, window, ctx }
        }

        fn frame(&mut self, button: Option<bool>) {
            let output = self.ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1000., 800.),
                    )),
                    ..default()
                },
                |ui| {
                    egui::Area::new(egui::Id::new("panel"))
                        .fixed_pos(egui::pos2(0., 700.))
                        .show(ui.ctx(), |ui| {
                            ui.allocate_space(egui::vec2(1000., 100.));
                        });
                },
            );
            output.drop_without_applying_deltas();
            let mut mouse = self
                .app
                .world_mut()
                .resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            match button {
                Some(true) => mouse.press(MouseButton::Left),
                Some(false) => mouse.release(MouseButton::Left),
                None => {}
            }
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_millis(20));
            self.app.update();
        }

        fn wait(&mut self, seconds: f32) {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(Duration::from_secs_f32(seconds));
        }

        /// Click at a place on the screen. What is selected then.
        fn click(&mut self, x: f32, y: f32) -> Vec<EntityId> {
            self.app
                .world_mut()
                .get_mut::<Window>(self.window)
                .unwrap()
                .set_cursor_position(Some(Vec2::new(x, y)));
            self.frame(None);
            self.frame(Some(true));
            self.frame(Some(false));
            self.app
                .world()
                .resource::<SelectionState>()
                .selected
                .clone()
        }

        fn hold(&mut self, key: KeyCode) {
            self.app
                .world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(key);
        }

        fn let_go(&mut self) {
            let mut keys = self.app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.release_all();
        }

        /// March a unit to another place on the screen.
        fn march(&mut self, unit: u64, x: f32, y: f32) {
            let world = self.app.world_mut();
            let mut visuals = world.query::<(&SimVisual, &mut Transform)>();
            for (visual, mut at) in visuals.iter_mut(world) {
                if visual.sim_id == EntityId(unit) {
                    at.translation = Vec3::new(x - 500., 400. - y, 0.);
                }
            }
        }
    }

    #[test]
    fn a_double_click_takes_the_players_own_of_that_kind_in_view() {
        let mut field = Field::new();
        assert_eq!(field.click(300., 300.), ids(&[1]));
        // Not the one off the screen, the one under the panel or the one
        // whose middle is past the edge, nor an archer or a rival's.
        assert_eq!(field.click(302., 301.), ids(&[1, 2, 3]));
        // A third click changes nothing, and a later one is a click again.
        assert_eq!(field.click(300., 300.), ids(&[1, 2, 3]));
        field.wait(1.);
        assert_eq!(field.click(300., 300.), ids(&[1]));
        field.wait(1.);
        assert_eq!(field.click(300., 300.), ids(&[1]));
        // Two quick clicks on two units are two clicks.
        assert_eq!(field.click(340., 300.), ids(&[7]));
        // The one that was clicked is taken however little of it is in view.
        field.click(3., 400.);
        assert_eq!(field.click(3., 400.), ids(&[1, 2, 3, 6]));
    }

    #[test]
    fn a_double_click_is_for_the_unit_that_was_there_first() {
        let mut field = Field::new();
        assert_eq!(field.click(500., 200.), ids(&[2]));
        // It walks on, and somebody else is there by the second click.
        field.march(2, 540., 200.);
        field.march(7, 500., 200.);
        assert_eq!(field.click(500., 200.), ids(&[1, 2, 3]));
        // Nobody is.
        field.wait(1.);
        assert_eq!(field.click(500., 200.), ids(&[7]));
        field.march(7, 560., 230.);
        assert_eq!(field.click(500., 200.), ids(&[7]));
    }

    #[test]
    fn shift_adds_them_and_ctrl_needs_one_click() {
        let mut field = Field::new();
        field.click(340., 300.);
        field.hold(KeyCode::ShiftLeft);
        assert_eq!(field.click(300., 300.), ids(&[7, 1]));
        assert_eq!(field.click(300., 300.), ids(&[7, 1, 2, 3]));
        field.let_go();
        for key in SET_KEYS {
            field.wait(1.);
            field.click(340., 300.);
            field.hold(key);
            assert_eq!(field.click(300., 300.), ids(&[1, 2, 3]), "{key:?}");
            field.let_go();
        }
        field.click(340., 300.);
        field.hold(KeyCode::ShiftRight);
        field.hold(KeyCode::ControlLeft);
        assert_eq!(field.click(300., 300.), ids(&[7, 1, 2, 3]));
    }

    #[test]
    fn buildings_and_rivals_are_only_ever_taken_one_at_a_time() {
        let mut field = Field::new();
        for (at, id) in [(200., 9), (800., 10)] {
            field.click(at, 100.);
            assert_eq!(field.click(at, 100.), ids(&[id]));
        }
        field.click(380., 300.);
        assert_eq!(field.click(380., 300.), ids(&[8]));
        field.hold(KeyCode::ControlLeft);
        assert_eq!(field.click(200., 100.), ids(&[9]));
        assert_eq!(field.click(380., 300.), ids(&[8]));
        // Open ground still clears the selection.
        assert!(field.click(600., 600.).is_empty());
    }
}
