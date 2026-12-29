//! Pointer input.
//!
//! Selection stays on the client. Orders become stamped commands on `SimSession`.
//! With Shift held they wait their turn ([`give`]).

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use shared::{BuildingType, EntityId, EntityType, GameCommand, PlayerId, RallyPoint};

use crate::game_state::GameState;
use crate::iso::screen_to_grid;
use crate::keys::Action;
use crate::presentation::SimVisual;
use crate::session::SimSession;

mod by_type;
mod intent;
#[cfg(test)]
mod key_tests;
pub(crate) mod orders;
#[cfg(test)]
mod queue_tests;
pub(crate) mod sorties;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputState>()
            .init_resource::<SelectionState>()
            .init_resource::<BuildingPlacementState>()
            .add_systems(
                Update,
                (
                    handle_pointer,
                    orders::inspect
                        .after(crate::session::drive_sim)
                        .before(crate::presentation::sync_presentation),
                )
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(OnExit(GameState::InGame), cancel_right_press)
            .add_systems(
                EguiPrimaryContextPass,
                (draw_drag_box, orders::draw).run_if(in_state(GameState::InGame)),
            );
    }
}

#[derive(Resource, Default)]
pub struct InputState {
    pub(crate) order_cursor: crate::cursor::OrderCursor,
    /// Exact result of releasing the current drag, including Shift and the
    /// army/civilian preference. Previewing never changes the real selection.
    pub(crate) box_preview: Vec<EntityId>,
    pub(crate) routes: orders::Routes,
    inspect: bool,
    pub left_held: bool,
    pub drag_start: Option<Vec2>,
    pub dragging: bool,
    /// Tells a double-click on a unit, which takes all of its kind in view.
    clicks: by_type::Clicks,
    pub mouse_screen: Option<Vec2>,
    /// Camera-plane position under the cursor.
    pub mouse_world: Option<Vec2>,
    /// Sim grid coordinate under the cursor (x, z).
    pub mouse_grid: Option<Vec2>,
    /// The visible unit or building under the cursor, if any (not while the
    /// cursor is over the HUD).
    pub hovered: Option<EntityId>,
    /// An order armed by its key (or the command card), which the next
    /// left click on the map gives the selected soldiers or air bases.
    pub armed: Option<Armed>,
    /// A map click only marks a tile. The card confirms the launch.
    pub(crate) missile: Option<MissileAim>,
    /// What an armed raid or cover would do where the pointer is.
    pub(crate) aim: Option<sorties::Aim>,
    /// What was given with Shift held and stays in hand for the next click.
    /// Letting go of Shift puts it away.
    again: Option<InHand>,
    /// The left press under way gave the armed order: letting it go
    /// selects nothing, so the soldiers it went to stay selected.
    pub order_press: bool,
    /// How long the key that armed an order has been held, in seconds: one
    /// that also pans the camera (A) is held for that, and arms nothing.
    pub armed_held: f32,
    /// The same of the key that calls aircraft home (S), while it may still
    /// turn out to be a tap.
    home_held: Option<f32>,
    /// A right-button press on open ground with units selected, waiting
    /// for its release: a click there is a move, a drag a formation.
    pub right_press: Option<RightPress>,
    /// Where the pointer is (grid) while that press is dragged: the
    /// formation faces from the press toward it.
    pub formation_to: Option<Vec2>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MissileAim {
    pub silo: EntityId,
    pub target: Option<(i32, i32)>,
    pub final_shot: bool,
}

impl MissileAim {
    pub fn valid(self, world: &shared::WorldSnapshot, me: PlayerId, selected: &[EntityId]) -> bool {
        selected == [self.silo]
            && world.launches_left() > 0
            && self.final_shot == (world.launches_left() == 1)
            && world.missiles.ready(self.silo, world.tick)
            && world
                .players
                .iter()
                .any(|p| p.id == me && p.status == shared::PlayerStatus::Playing)
            && world.entities.iter().any(|e| {
                e.id == self.silo
                    && e.owner == Some(me)
                    && e.entity_type == EntityType::Building(BuildingType::MissileSilo)
                    && e.assimilating.is_none()
                    && e.construction.is_none()
            })
    }
}

pub(crate) fn missile_tile(grid: Vec2, fog: Option<&crate::fog::FogOfWar>) -> Option<(i32, i32)> {
    let at = (grid + Vec2::splat(0.5)).floor();
    if !at.is_finite() || at.abs().max_element() > crate::iso::MAP_HALF as f32 {
        return None;
    }
    fog.filter(|f| f.at(at.x, at.y) != crate::fog::Knowledge::Unexplored)
        .map(|_| (at.x as i32, at.y as i32))
}

/// An order that waits for a click on the map to say where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    /// Go there, fighting what they meet on the way (A).
    AttackMove,
    /// Walk back and forth between where they stand and there (P).
    Patrol,
    /// For air bases: bomb what is there (R).
    Raid,
    /// For air bases: keep squadrons over there (C).
    Cover,
}

impl Armed {
    /// Whether it is given to air bases, rather than to soldiers.
    pub fn flies(self) -> bool {
        matches!(self, Armed::Raid | Armed::Cover)
    }

    /// The order itself, for `units` and the place clicked.
    pub fn order(self, units: Vec<EntityId>, at: Vec2) -> GameCommand {
        match self {
            Armed::Raid | Armed::Cover => sorties::order(self, units, at, false),
            Armed::AttackMove => GameCommand::AttackMove {
                entities: units,
                target_x: at.x,
                target_z: at.y,
            },
            Armed::Patrol => GameCommand::Patrol {
                entities: units,
                target_x: at.x,
                target_z: at.y,
            },
        }
    }

    /// What arms it.
    fn action(self) -> Action {
        match self {
            Armed::AttackMove => Action::AttackMove,
            Armed::Patrol => Action::Patrol,
            Armed::Raid => Action::Raid,
            Armed::Cover => Action::Cover,
        }
    }

    /// Its name, beside the pointer while it waits.
    pub fn label(self) -> &'static str {
        match self {
            Armed::AttackMove => "Attack-move",
            Armed::Patrol => "Patrol",
            Armed::Raid => "Raid",
            Armed::Cover => "Cover",
        }
    }
}

/// What a left click on the map gives instead of selecting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InHand {
    Order(Armed),
    Building(BuildingType),
}

/// Where a right-button press began, on screen and on the grid, and whether
/// the order it gives is to wait its turn.
#[derive(Clone, Copy, Debug)]
pub struct RightPress {
    pub screen: Vec2,
    pub grid: Vec2,
    pub last: bool,
}

impl InputState {
    /// A formation being dragged out: its centre (where the press began)
    /// and the way it is to face, if the drag has gone far enough.
    pub fn formation_drag(&self) -> Option<(Vec2, Vec2)> {
        let press = self.right_press?;
        let to = self.formation_to?;
        let facing = to - press.grid;
        (facing.length() > MIN_FACING).then(|| (press.grid, facing.normalize()))
    }

    /// Forget a right-button press that hasn't been let go: no order.
    pub fn cancel_right_press(&mut self) {
        self.right_press = None;
        self.formation_to = None;
    }
}

/// Leaving the match (paused, or over) calls off a right-button drag, so it
/// doesn't send its order on coming back.
fn cancel_right_press(mut input: ResMut<InputState>) {
    input.cancel_right_press();
    input.missile = None;
    input.left_held = false;
    input.dragging = false;
    input.drag_start = None;
    input.box_preview.clear();
    input.inspect = false;
    input.routes.clear();
    input.order_cursor = default();
    input.aim = None;
}

/// A formation drag shorter than this on the grid, in tiles, gives no
/// facing: the order is a plain move.
const MIN_FACING: f32 = 0.3;

#[derive(Resource)]
pub struct SelectionState {
    pub selected: Vec<EntityId>,
    pub active_player: PlayerId,
}

impl Default for SelectionState {
    fn default() -> Self {
        Self {
            selected: Vec::new(),
            active_player: PlayerId::PLAYER_1,
        }
    }
}

impl SelectionState {
    pub fn clear(&mut self) {
        self.selected.clear();
    }

    pub fn select(&mut self, entities: Vec<EntityId>) {
        self.selected = entities;
    }

    pub fn add(&mut self, entity: EntityId) {
        if !self.selected.contains(&entity) {
            self.selected.push(entity);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }
}

#[derive(Resource, Default)]
pub struct BuildingPlacementState {
    pub placing: Option<BuildingType>,
    /// Both the grid and the expanded catalog use this tab.
    pub category: shared::BuildingCategory,
    /// The building being inspected, or None while the catalog is closed.
    pub catalog_focus: Option<BuildingType>,
    /// The building whose whole tree of research is open over the map. It
    /// closes with the building's card.
    pub research_tree: Option<EntityId>,
    /// Why the building can't go under the cursor, if it can't (water,
    /// overlap, cost). Updated every frame by the placement ghost.
    pub blocked: Option<String>,
    /// Trees or peaks the building would claim at a valid site.
    pub claims: Vec<shared::EntityId>,
    /// Nearby trees or peaks taken by visible workplaces, even when the
    /// proposed site is blocked. These never count toward the forecast.
    pub(crate) claimed_nearby: Vec<shared::EntityId>,
    /// For the valid snapped site only. Never used to approve an order.
    pub(crate) forecast: Option<crate::planning::Forecast>,
    /// Placing a wall: the border tile clicked first, where it starts. The
    /// second click is where it ends (`GameCommand::BuildWall`).
    pub wall_from: Option<(i32, i32)>,
    /// Placing a wall: how many pieces it would be, and its gates.
    pub wall_note: Option<String>,
}

const DRAG_THRESHOLD: f32 = 6.0;
/// Seconds a key that also pans the camera must be held for it to count as
/// panning, not as the order it arms.
const PAN_HOLD: f32 = 0.25;

pub fn handle_pointer(
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
    visuals: Query<(&SimVisual, &Transform)>,
    mut input_state: ResMut<InputState>,
    mut selection: ResMut<SelectionState>,
    mut placement: ResMut<BuildingPlacementState>,
    mut session: NonSendMut<SimSession>,
    mut egui: EguiContexts,
    mut move_markers: ResMut<crate::render::MoveMarkerQueue>,
    art_loading: Res<crate::render::MatchArtLoading>,
    tips: Res<crate::ui::Tips>,
    fog: Option<Res<crate::fog::FogOfWar>>,
    (settings, mut telemetry): (
        Res<crate::settings::Settings>,
        Option<ResMut<crate::telemetry::Telemetry>>,
    ),
) {
    let keys = &settings.keys;
    let tapped = |action| keys.just_pressed(action, &keyboard);
    session.feedback.tick(time.delta_secs());
    input_state.inspect = false;
    input_state.order_cursor = default();
    input_state.box_preview.clear();
    input_state.aim = None;
    // A local match waiting for its art takes no orders: there is nothing
    // to see to give them by. Nor one held for its tips (`Tips::holds`).
    if (art_loading.waiting() || tips.holds()) && !session.remote {
        return;
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };

    let (pointer_blocked, keyboard_blocked) = match egui.ctx_mut() {
        Ok(ctx) => (
            crate::ui::ui_wants_pointer(ctx),
            crate::ui::blocks_shortcuts(ctx),
        ),
        Err(_) => (false, false),
    };

    // Shift adds: to the selection, or an order to the end of those given.
    let shift = keyboard.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    // What it adds to is worth seeing meanwhile.
    input_state.inspect = !keyboard_blocked
        && (keys.pressed(Action::ShowOrders, &keyboard)
            || shift && orders::any_waiting(&session, &selection));
    let cursor = window.cursor_position();
    if let Some(cursor) = cursor {
        input_state.mouse_screen = Some(cursor);
        if let Ok(world) = camera.viewport_to_world_2d(camera_transform, cursor) {
            input_state.mouse_world = Some(world);
            input_state.mouse_grid = Some(screen_to_grid(world));
        }
    }
    let hits = match (cursor, input_state.mouse_world) {
        (Some(_), Some(world)) if !pointer_blocked => intent::pick(&visuals, world),
        _ => default(),
    };
    input_state.hovered = hits.object.or(hits.flight);

    // What has died or been destroyed drops out of the selection, and so
    // does whoever went into a building: out of sight, it
    // takes no orders.
    if let Some(snapshot) = session.current.as_ref() {
        selection.selected.retain(|id| {
            snapshot
                .entities
                .binary_search_by_key(id, |entity| entity.id)
                .is_ok_and(|at| snapshot.entities[at].inside.is_none())
        });
    }
    let me = selection.active_player;
    if let Some(mut aim) = input_state.missile {
        let cancel = mouse.just_pressed(MouseButton::Right)
            || (!keyboard_blocked && keyboard.just_pressed(KeyCode::Escape));
        if cancel
            || session.watching()
            || !session
                .current
                .as_ref()
                .is_some_and(|w| aim.valid(w, me, &selection.selected))
        {
            input_state.missile = None;
            return;
        }
        // Left clicks never fire, even with Shift or a double click.
        // A bad second click must not leave a previous target confirmed.
        if !pointer_blocked && mouse.just_pressed(MouseButton::Left) {
            aim.target = cursor
                .and_then(|_| input_state.mouse_grid)
                .and_then(|grid| missile_tile(grid, fog.as_deref()));
            input_state.missile = Some(aim);
            session
                .feedback
                .explain(aim.target.is_none().then_some("Choose an explored tile"));
        }
        return;
    }
    let fighters = fighters_selected(&session, &selection);
    let bases = sorties::bases_selected(&session, &selection);
    let nobody = |armed: Armed| {
        if armed.flies() {
            bases.is_empty()
        } else {
            fighters.is_empty()
        }
    };
    if input_state.armed.is_some_and(nobody) {
        input_state.armed = None;
    }
    // A press that gave an armed order is over once the button is up,
    // wherever it was let go.
    if !mouse.pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left) {
        input_state.order_press = false;
    }
    if let Some(given) = input_state.again.filter(|_| !shift) {
        input_state.again = None;
        if input_state.armed.map(InHand::Order) == Some(given) {
            input_state.armed = None;
        }
        if placement.placing.map(InHand::Building) == Some(given) {
            placement.placing = None;
        }
    }

    if keyboard_blocked {
        // The UI owns the keys.
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.research_tree.is_some() {
        placement.research_tree = None;
    } else if keyboard.just_pressed(KeyCode::Escape) && input_state.armed.is_some() {
        input_state.armed = None;
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.placing.is_some() {
        placement.placing = None;
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.catalog_focus.is_some() {
        placement.catalog_focus = None;
    } else if tapped(Action::Stop) && !selection.is_empty() {
        let grounded = own_units_selected(&session, &selection).is_empty();
        if !bases.is_empty() && grounded && keys.pans(Action::Stop) {
            input_state.home_held = Some(0.0);
        } else {
            input_state.armed = None;
            session.enqueue(GameCommand::Stop {
                entities: sorties::and_bases(&selection.selected, &bases),
            });
        }
    } else if tapped(Action::Delete) {
        if let Some(order) = delete_order(&session, &selection) {
            session.enqueue(order);
        }
    } else if tapped(Action::AttackMove)
        && !fighters.is_empty()
        && placement.placing.is_none()
        && placement.catalog_focus.is_none()
    {
        input_state.armed = Some(Armed::AttackMove);
    } else if tapped(Action::Patrol)
        && !fighters.is_empty()
        && placement.placing.is_none()
        && placement.catalog_focus.is_none()
    {
        input_state.armed = Some(Armed::Patrol);
    } else if let Some(armed) = sorties::armed_by(keys, &keyboard).filter(|_| !bases.is_empty()) {
        input_state.armed = Some(armed);
    }
    // A is also the camera's pan-left key: held down to pan, it disarms
    // the attack-move it armed. So does any other key given both.
    let panning = input_state
        .armed
        .map(Armed::action)
        .filter(|&action| keys.pans(action) && keys.pressed(action, &keyboard));
    if panning.is_some() {
        input_state.armed_held += time.delta_secs();
        if input_state.armed_held > PAN_HOLD {
            input_state.armed = None;
        }
    } else {
        input_state.armed_held = 0.0;
    }
    // S is the pan-down key. A raid is aimed and watched far from its base,
    // so for air bases alone a tap of it is the order too, and holding it
    // neither calls anyone home nor puts an armed raid away.
    if let Some(held) = input_state.home_held.take().filter(|_| !keyboard_blocked) {
        if keys.pressed(Action::Stop, &keyboard) {
            let held = held + time.delta_secs();
            input_state.home_held = (held <= PAN_HOLD).then_some(held);
        } else if !bases.is_empty() {
            input_state.armed = None;
            session.enqueue(GameCommand::Stop {
                entities: sorties::and_bases(&selection.selected, &bases),
            });
        }
    }

    if let Some(armed) = input_state.armed.filter(|armed| armed.flies()) {
        let pointer = input_state
            .mouse_grid
            .filter(|_| !pointer_blocked)
            .map(|grid| (hits.object, grid));
        input_state.aim = sorties::aimed(armed, &session, me, &bases, pointer, fog.as_deref());
    }

    // A right-button press on open ground is settled when it is let go: a
    // drag lines the selection up facing the way it went (`formation_drag`),
    // a click is a plain move. It may end over the command bar. Esc calls it
    // off (rather than pausing: `handle_pause_input`), and while it is held
    // nothing else is done with the pointer, so the selection it will order
    // can't change under it.
    if let Some(press) = input_state.right_press {
        if keyboard.just_pressed(KeyCode::Escape) {
            input_state.cancel_right_press();
            return;
        }
        if mouse.pressed(MouseButton::Right) && !selection.is_empty() {
            // A drag forms up only units on land: ships alone just move.
            let forms_up =
                !crate::render::formation_members(&session, &selection.selected).is_empty();
            if let (Some(now), Some(grid), true) =
                (input_state.mouse_screen, input_state.mouse_grid, forms_up)
            {
                if input_state.formation_to.is_some() || now.distance(press.screen) > DRAG_THRESHOLD
                {
                    input_state.formation_to = Some(grid);
                }
            }
            return;
        } else {
            let formation = input_state.formation_drag();
            input_state.right_press = None;
            input_state.formation_to = None;
            if !selection.is_empty() {
                let (target, facing) = match formation {
                    Some((center, facing)) => (center, Some([facing.x, facing.y])),
                    None => {
                        let cache = session.current.as_ref().and_then(|snapshot| {
                            crate::rare_sites::ruin_at(snapshot, me, fog.as_deref(), press.grid)
                        });
                        (cache.unwrap_or(press.grid), None)
                    }
                };
                travel_hint(&mut session, &selection.selected, target, fog.as_deref());
                let order = GameCommand::Move {
                    entities: selection.selected.clone(),
                    target_x: target.x,
                    target_z: target.y,
                    facing,
                };
                if give(&mut session, order, press.last) && facing.is_none() {
                    move_markers.0.push(target);
                }
            }
            return;
        }
    }

    // A box drag that started on the map may end over the command bar.
    if pointer_blocked && !input_state.left_held {
        input_state.left_held = false;
        input_state.dragging = false;
        input_state.drag_start = None;
        return;
    }

    let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
    if mouse.just_pressed(MouseButton::Left) {
        if let Some(armed) = input_state.armed.filter(|armed| armed.flies()) {
            // One nothing would come of leaves it armed, to try elsewhere.
            // One squadron sent with Shift leaves it in hand for the next,
            // until Shift is let go like any other order.
            input_state.order_press = true;
            if let Some(aim) = input_state.aim.clone().filter(|aim| aim.over_map) {
                session.feedback.explain(aim.problem);
                if aim.problem.is_none() {
                    session.enqueue(sorties::order(armed, bases, aim.at, shift));
                    move_markers.0.push(aim.at);
                    if shift && armed == Armed::Raid {
                        input_state.again = Some(InHand::Order(armed));
                    } else {
                        input_state.armed = None;
                    }
                }
            }
            return;
        }
        if let Some(armed) = input_state.armed.take() {
            if let Some(grid) = input_state.mouse_grid {
                travel_hint(&mut session, &fighters, grid, fog.as_deref());
                if give(&mut session, armed.order(fighters.clone(), grid), shift) {
                    move_markers.0.push(grid);
                }
            }
            if shift {
                input_state.armed = Some(armed);
                input_state.again = Some(InHand::Order(armed));
            }
            input_state.order_press = true;
            return;
        }
    }

    if mouse.just_pressed(MouseButton::Left) {
        use protocol::telemetry::PlacementOutcome;
        let order = |issued| {
            if issued {
                PlacementOutcome::Issued
            } else {
                PlacementOutcome::QueueFull
            }
        };
        let mut attempt = |building, outcome| {
            if let Some(reports) = telemetry.as_deref_mut().filter(|_| settings.share_usage) {
                reports.placement(building, outcome);
            }
        };
        // A wall: the first click is where it starts on the border, the
        // second where it ends.
        if placement.placing == Some(BuildingType::Wall) {
            // Like an armed order's, these clicks select nothing when let go:
            // the builders stay selected between the two.
            input_state.order_press = true;
            if let Some(grid) = input_state.mouse_grid {
                let me = selection.active_player;
                let snapped = session.info.as_ref().and_then(|info| {
                    shared::walls::snap_to_border(info.map(), info.territory(), me, grid.x, grid.y)
                });
                match (placement.wall_from, snapped) {
                    (None, Some(start)) => placement.wall_from = Some(start),
                    (Some(start), Some(end)) => {
                        let preview = crate::render::walls::wall_preview(
                            &session,
                            me,
                            Some(start),
                            grid,
                            fog.as_deref(),
                        );
                        if preview.problem.is_none() && !preview.plan.is_empty() {
                            let wall = GameCommand::BuildWall {
                                builders: selection.selected.clone(),
                                from: [start.0, start.1],
                                to: [end.0, end.1],
                            };
                            let issued = give(&mut session, wall, shift);
                            attempt(BuildingType::Wall, order(issued));
                            placement.wall_from = None;
                            if shift {
                                input_state.again = Some(InHand::Building(BuildingType::Wall));
                            } else {
                                placement.placing = None;
                            }
                        } else {
                            attempt(BuildingType::Wall, PlacementOutcome::Wall);
                            session.feedback.refuse();
                        }
                    }
                    (_, None) => {
                        attempt(BuildingType::Wall, PlacementOutcome::Wall);
                        session.feedback.refuse();
                    }
                }
            }
            return;
        }
        if let Some(building) = placement.placing {
            if let Some(grid) = input_state.mouse_grid {
                // Same rules the sim enforces; a refused site keeps placement
                // open so the player can pick another spot.
                let step = crate::render::placement_step(&session, Some(building), grid);
                if let Some((outcome, _)) = crate::render::placement_check(
                    &session,
                    selection.active_player,
                    building,
                    step,
                    fog.as_deref(),
                ) {
                    attempt(building, outcome);
                    session.feedback.refuse();
                    return;
                }
                let site = GameCommand::Build {
                    // Every selected citizen helps; the sim ignores the rest.
                    builders: selection.selected.clone(),
                    building_type: building,
                    grid_x: step.x,
                    grid_z: step.y,
                };
                let issued = give(&mut session, site, shift);
                attempt(building, order(issued));
                if shift {
                    // Its builders stay selected for the next.
                    input_state.order_press = true;
                    input_state.again = Some(InHand::Building(building));
                } else {
                    placement.placing = None;
                }
            }
            return;
        }
        input_state.left_held = true;
        input_state.drag_start = input_state.mouse_screen;
        input_state.dragging = false;
    }

    if input_state.left_held {
        if let (Some(start), Some(now)) = (input_state.drag_start, input_state.mouse_screen) {
            if start.distance(now) > DRAG_THRESHOLD {
                input_state.dragging = true;
            }
        }
    }

    let snapshot = session.current.as_ref();
    if let (true, Some(start), Some(end)) = (
        input_state.dragging,
        input_state.drag_start,
        input_state.mouse_screen,
    ) {
        let mut boxed = Vec::new();
        for (visual, transform) in &visuals {
            if !visual.revealed || !matches!(visual.kind, EntityType::Unit(_)) {
                continue;
            }
            let center = visual.pick_center(transform.translation.truncate());
            let Ok(screen) = camera.world_to_viewport(camera_transform, center.extend(0.0)) else {
                continue;
            };
            if rect_contains(start, end, screen) && owned(snapshot, visual.sim_id, me) {
                boxed.push(visual.sim_id);
            }
        }
        input_state.box_preview = drag_result(snapshot, &selection, &boxed, shift);
    }

    if mouse.just_released(MouseButton::Left) && input_state.order_press {
        // The click that said where an armed order goes selects nothing.
        input_state.order_press = false;
    } else if mouse.just_released(MouseButton::Left) {
        if input_state.dragging {
            input_state.clicks.forget();
            selection.select(std::mem::take(&mut input_state.box_preview));
        } else if let (Some(world), Some(screen)) =
            (input_state.mouse_world, input_state.mouse_screen)
        {
            let clicked = pick_closest(&visuals, snapshot, me, world);
            let unit = clicked.filter(|&id| by_type::kind_of(snapshot, id, me).is_some());
            let twice = input_state
                .clicks
                .note(unit, screen, time.elapsed_secs_f64());
            // Ctrl and a click does what a double-click does.
            let ctrl = keyboard.any_pressed(crate::control_groups::SET_KEYS);
            let picks = twice
                .or(unit.filter(|_| ctrl))
                .map(|unit| {
                    let ctx = egui.ctx_mut().ok().map(|ctx| &*ctx);
                    let in_view = by_type::in_view(&visuals, camera, camera_transform, window, ctx);
                    by_type::like(snapshot, unit, in_view, me)
                })
                .filter(|units| !units.is_empty())
                .unwrap_or_else(|| clicked.into_iter().collect());
            if !picks.is_empty() {
                if shift && mine_only(snapshot, &selection) {
                    for id in picks {
                        selection.add(id);
                    }
                } else {
                    selection.select(picks);
                }
            } else if let Some(enemy) = hits
                .object
                .or(hits.flight)
                .filter(|id| enemy_of(snapshot, *id, me))
            {
                // A rival's, to look at: it takes no orders.
                selection.select(vec![enemy]);
            } else if !shift {
                selection.clear();
            }
        }
        input_state.left_held = false;
        input_state.dragging = false;
        input_state.drag_start = None;
    }

    if mouse.just_pressed(MouseButton::Right) && input_state.armed.is_some() {
        // Right click puts an armed order away.
        input_state.armed = None;
        return;
    }
    if input_state.armed.is_some()
        || placement.placing.is_some()
        || input_state.left_held
        || pointer_blocked
        || selection.is_empty()
        || session.watching()
        || !mine_only(snapshot, &selection)
    {
        return;
    }
    let (Some(grid), Some(screen)) = (input_state.mouse_grid, cursor) else {
        return;
    };
    let intent = intent::resolve(&session, &selection, hits, grid, fog.as_deref());
    input_state.order_cursor = intent.cursor;
    if !mouse.just_pressed(MouseButton::Right) {
        return;
    }
    session.feedback.explain(intent.notice);
    if intent.move_ground {
        input_state.right_press = Some(RightPress {
            screen,
            grid,
            last: shift,
        });
        input_state.formation_to = None;
        return;
    }
    if intent.rally_ground {
        move_markers.0.push(grid);
    }
    for command in intent.commands {
        let command = if shift {
            sorties::by_one(command)
        } else {
            command
        };
        give(&mut session, command, shift);
    }
}

/// Give an order. With `last` it goes to the end of what its units are
/// doing, rather than replacing it. Whether it went out: units with as many
/// orders waiting as they can have take no more, and the player is told.
pub(crate) fn give(session: &mut SimSession, command: GameCommand, last: bool) -> bool {
    let command = if last { command.queued() } else { command };
    if let (GameCommand::Queue { units, order }, Some(world)) = (&command, &session.current) {
        if !orders::room_for(world, units, order) {
            session.feedback.explain(Some("Too many orders waiting"));
            return false;
        }
    }
    session.enqueue(command);
    true
}

/// Travel is still issued. On incompatible terrain the sim usually moves
/// the group as close as it can, and can spread a formation over both banks.
pub(crate) fn travel_hint(
    session: &mut SimSession,
    selected: &[EntityId],
    to: Vec2,
    fog: Option<&crate::fog::FogOfWar>,
) {
    let (Some(info), Some(snapshot)) = (&session.info, &session.current) else {
        return;
    };
    if let Some(note) = intent::travel_warning(info, snapshot, session.player, selected, to, fog) {
        session.feedback.explain(Some(note));
    }
}

/// Entries in a snapshot are in simulation id order.
fn lookup(snapshot: &shared::WorldSnapshot, id: EntityId) -> Option<&shared::EntitySnapshot> {
    let i = snapshot.entities.binary_search_by_key(&id, |e| e.id).ok()?;
    Some(&snapshot.entities[i])
}

fn draw_drag_box(
    mut contexts: EguiContexts,
    input: Res<InputState>,
    settings: Res<crate::settings::Settings>,
) {
    let scale = settings.ui_scale.max(0.1);
    if let Some(armed) = input.armed {
        draw_armed_cursor(&mut contexts, &input, armed, scale);
    }
    if !input.dragging {
        return;
    }
    let (Some(start), Some(end)) = (input.drag_start, input.mouse_screen) else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let rect = egui::Rect::from_two_pos(
        egui::pos2(start.x / scale, start.y / scale),
        egui::pos2(end.x / scale, end.y / scale),
    );
    let painter = ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("selection_drag"),
    ));
    painter.rect_filled(
        rect,
        2.0,
        egui::Color32::from_rgba_unmultiplied(250, 218, 144, 18),
    );
    for (width, colour) in [
        (3.0, egui::Color32::from_black_alpha(120)),
        (1.2, egui::Color32::from_rgb(252, 222, 159)),
    ] {
        painter.rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(width, colour),
            egui::StrokeKind::Middle,
        );
    }
}

/// A ring at the cursor while an order is armed, with its name: red for an
/// attack-move or a raid, gold for a patrol, blue for cover. For a raid or
/// cover, what would come of it here too, and grey if nothing would.
fn draw_armed_cursor(contexts: &mut EguiContexts, input: &InputState, armed: Armed, scale: f32) {
    let (Some(at), Ok(ctx)) = (input.mouse_screen, contexts.ctx_mut()) else {
        return;
    };
    let centre = egui::pos2(at.x / scale, at.y / scale);
    let aim = input.aim.as_ref();
    let label = aim.map_or(armed.label(), |aim| aim.label.as_str());
    let colour = match armed {
        _ if aim.is_some_and(|aim| aim.problem.is_some()) => egui::Color32::from_gray(190),
        Armed::AttackMove | Armed::Raid => egui::Color32::from_rgb(230, 70, 60),
        Armed::Patrol => egui::Color32::from_rgb(236, 196, 92),
        Armed::Cover => egui::Color32::from_rgb(120, 200, 240),
    };
    egui::Area::new(egui::Id::new("attack_move_cursor"))
        .fixed_pos(egui::pos2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .interactable(false)
        .show(ctx, |ui| {
            let painter = ui.painter();
            painter.circle_stroke(centre, 11.0, egui::Stroke::new(2.0_f32, colour));
            for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                painter.line_segment(
                    [
                        centre + egui::vec2(dx * 6.0, dy * 6.0),
                        centre + egui::vec2(dx * 15.0, dy * 15.0),
                    ],
                    egui::Stroke::new(2.0_f32, colour),
                );
            }
            // On a dark plate, since they may lie over anything.
            let font = egui::FontId::proportional(13.0);
            let words = painter.layout_no_wrap(label.to_owned(), font, colour);
            let edge = egui::vec2(6.0, 2.0);
            let plate = centre + egui::vec2(14.0, 13.0);
            let plate = egui::Rect::from_min_size(plate, words.size() + 2.0 * edge);
            painter.rect_filled(plate, 3.0, crate::ui::theme::palette::HUD);
            painter.galley(plate.min + edge, words, colour);
        });
}

fn rect_contains(a: Vec2, b: Vec2, point: Vec2) -> bool {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    point.x >= min_x && point.x <= max_x && point.y >= min_y && point.y <= max_y
}

/// The selected buildings that send the units they train out onto the map,
/// if the selection has no units of the player's in it; empty otherwise.
fn trainers_only(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    let mine: Vec<&shared::EntitySnapshot> = selection
        .selected
        .iter()
        .filter_map(|id| lookup(snapshot, *id))
        .filter(|e| e.owner == Some(selection.active_player))
        .collect();
    if mine
        .iter()
        .any(|e| matches!(e.entity_type, EntityType::Unit(_)))
    {
        return Vec::new();
    }
    mine.iter()
        .filter(|e| e.construction.is_none())
        .filter(|e| match e.entity_type {
            EntityType::Building(b) => info
                .building_def(b)
                .is_some_and(|def| def.sends_units_out()),
            _ => false,
        })
        .map(|e| e.id)
        .collect()
}

/// What the Delete key orders. With a foundation of the player's among the
/// selection it takes that back and spares any units: a slip of the key costs
/// no more than it has to. Finished buildings it never touches.
fn delete_order(session: &SimSession, selection: &SelectionState) -> Option<GameCommand> {
    let snapshot = session.current.as_ref()?;
    let sites = own_foundations(snapshot, &selection.selected, selection.active_player);
    if !sites.is_empty() {
        return Some(GameCommand::CancelFoundation { sites });
    }
    let entities = own_units(snapshot, &selection.selected, selection.active_player);
    (!entities.is_empty()).then_some(GameCommand::Delete { entities })
}

/// Which of `selected` are foundations of `player`'s, in the order selected.
fn own_foundations(
    snapshot: &shared::WorldSnapshot,
    selected: &[EntityId],
    player: PlayerId,
) -> Vec<EntityId> {
    selected
        .iter()
        .filter_map(|id| lookup(snapshot, *id))
        .filter(|e| e.owner == Some(player) && e.construction.is_some())
        .map(|e| e.id)
        .collect()
}

/// The selected units of the player's own, which they may delete.
pub fn own_units_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    session.current.as_ref().map_or_else(Vec::new, |snapshot| {
        own_units(snapshot, &selection.selected, selection.active_player)
    })
}

/// Which of `selected` are units of `player`'s out on the map (not inside
/// a building, nor in the air), in the order selected.
fn own_units(
    snapshot: &shared::WorldSnapshot,
    selected: &[EntityId],
    player: PlayerId,
) -> Vec<EntityId> {
    selected
        .iter()
        .filter_map(|id| lookup(snapshot, *id))
        .filter(|e| e.owner == Some(player) && e.inside.is_none() && !e.airborne())
        .filter(|e| matches!(e.entity_type, EntityType::Unit(_)))
        .map(|e| e.id)
        .collect()
}

/// Soldiers and warships eligible for an armed attack-move or patrol.
/// Citizens can attack a specific enemy by right-click instead, and
/// squadrons take their orders through their base (`sorties`).
pub fn fighters_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    selection
        .selected
        .iter()
        .filter_map(|id| lookup(snapshot, *id))
        .filter(|e| e.owner == Some(selection.active_player) && e.air.is_none())
        .filter(|e| match e.entity_type {
            EntityType::Unit(unit) => {
                unit != shared::UnitType::Citizen
                    && info.unit_def(unit).is_some_and(|def| def.fights())
            }
            _ => false,
        })
        .map(|e| e.id)
        .collect()
}

/// Whether everything selected is the player's own (a rival's unit or
/// building is selected only to look at).
fn mine_only(snapshot: Option<&shared::WorldSnapshot>, selection: &SelectionState) -> bool {
    selection
        .selected
        .iter()
        .all(|id| owned(snapshot, *id, selection.active_player))
}

/// Whether `id` belongs to another player (not to nature, nor to `player`).
fn enemy_of(snapshot: Option<&shared::WorldSnapshot>, id: EntityId, player: PlayerId) -> bool {
    snapshot
        .and_then(|snapshot| lookup(snapshot, id))
        .and_then(|entity| entity.owner)
        .is_some_and(|owner| owner != player && !owner.is_neutral())
}

/// Whether `id` is a finished wonder, which nobody can attack.
fn finished_wonder(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    id: EntityId,
) -> bool {
    let Some(entity) = snapshot.and_then(|s| lookup(s, id)) else {
        return false;
    };
    let EntityType::Building(kind) = entity.entity_type else {
        return false;
    };
    entity.construction.is_none()
        && session
            .info
            .as_ref()
            .and_then(|info| info.building_def(kind))
            .is_some_and(|def| def.is_wonder())
}

/// Whether `unit` goes into a finished building of `def`'s kind: a soldier
/// its garrison admits, or a citizen let out of such a building going back
/// to work inside it (a scholar into a university).
pub(crate) fn goes_inside(def: &shared::BuildingDef, unit: &shared::EntitySnapshot) -> bool {
    let EntityType::Unit(unit_type) = unit.entity_type else {
        return false;
    };
    match (&def.garrison, def.work_inside()) {
        (Some(garrison), _) => garrison.admits(unit_type),
        (None, Some(work)) => unit.vocation == Some(work.workers),
        (None, None) => false,
    }
}

fn owned(snapshot: Option<&shared::WorldSnapshot>, id: EntityId, player: PlayerId) -> bool {
    snapshot
        .and_then(|snapshot| lookup(snapshot, id))
        .and_then(|entity| entity.owner)
        == Some(player)
}

fn drag_result(
    snapshot: Option<&shared::WorldSnapshot>,
    selection: &SelectionState,
    boxed: &[EntityId],
    shift: bool,
) -> Vec<EntityId> {
    let mut picks = if shift && mine_only(snapshot, selection) {
        selection.selected.clone()
    } else {
        Vec::new()
    };
    for id in box_pick(snapshot, boxed) {
        if !picks.contains(&id) {
            picks.push(id);
        }
    }
    picks
}

/// Which of the things in a drag's box it selects: units only, never a
/// building, and of the army (soldiers and scouts) and everyone else
/// (citizens, boats, caravans) only the larger group, the army when there
/// are as many of each. Never aircraft, which take no orders themselves.
fn box_pick(snapshot: Option<&shared::WorldSnapshot>, boxed: &[EntityId]) -> Vec<EntityId> {
    let (soldiers, others): (Vec<_>, Vec<_>) = boxed
        .iter()
        .filter_map(|id| {
            let entity = lookup(snapshot?, *id)?;
            match entity.entity_type {
                EntityType::Unit(unit) if entity.air.is_none() => Some((*id, unit)),
                _ => None,
            }
        })
        .partition(|(_, unit)| unit.is_military_or_scout());
    let larger = if soldiers.len() >= others.len() {
        soldiers
    } else {
        others
    };
    larger.into_iter().map(|(id, _)| id).collect()
}

/// The player's own unit or building nearest the pointer. Aircraft pass over
/// everything, so one is picked only where there is nothing else.
fn pick_closest(
    visuals: &Query<(&SimVisual, &Transform)>,
    snapshot: Option<&shared::WorldSnapshot>,
    player: PlayerId,
    world: Vec2,
) -> Option<EntityId> {
    let mut best: Option<(EntityId, (bool, f32))> = None;
    for (visual, transform) in visuals.iter() {
        // Units and buildings only: never a tree or a peak.
        if !visual.revealed || matches!(visual.kind, EntityType::ResourceNode(_)) {
            continue;
        }
        let Some(distance) = visual.pick_distance(transform.translation.truncate(), world) else {
            continue;
        };
        // Looked up last: only what is under the cursor.
        if !owned(snapshot, visual.sim_id, player) {
            continue;
        }
        let rank = (visual.flies(), distance);
        if best.is_none_or(|(_, held)| rank < held) {
            best = Some((visual.sim_id, rank));
        }
    }
    best.map(|(id, _)| id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{EntitySnapshot, UnitType, WorldSnapshot};

    fn entity(id: u64, kind: EntityType, owner: PlayerId) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId::new(id),
            entity_type: kind,
            position: [0.0; 3],
            owner: Some(owner),
            health: Some((25, 25)),
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    #[test]
    fn an_armed_order_sends_its_own_command_to_the_place_clicked() {
        let units = vec![EntityId::new(4), EntityId::new(7)];
        let at = Vec2::new(12.5, -3.0);
        assert!(matches!(
            Armed::AttackMove.order(units.clone(), at),
            GameCommand::AttackMove { entities, target_x, target_z }
                if entities == units && (target_x, target_z) == (12.5, -3.0)
        ));
        assert!(matches!(
            Armed::Patrol.order(units.clone(), at),
            GameCommand::Patrol { entities, target_x, target_z }
                if entities == units && (target_x, target_z) == (12.5, -3.0)
        ));
        assert_ne!(Armed::AttackMove.label(), Armed::Patrol.label());
    }

    #[test]
    fn only_the_players_own_units_out_on_the_map_are_deleted() {
        let me = PlayerId::PLAYER_1;
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            entity(1, EntityType::Unit(UnitType::Citizen), me),
            entity(2, EntityType::Unit(UnitType::Infantry), PlayerId::PLAYER_2),
            entity(3, EntityType::Building(BuildingType::Barracks), me),
            EntitySnapshot {
                inside: Some(EntityId::new(9)),
                ..entity(4, EntityType::Unit(UnitType::Scholar), me)
            },
            entity(5, EntityType::Unit(UnitType::Archer), me),
        ];
        let selected: Vec<EntityId> = [5, 1, 2, 3, 4, 6].map(EntityId::new).to_vec();
        assert_eq!(
            own_units(&snapshot, &selected, me),
            vec![EntityId::new(5), EntityId::new(1)]
        );
    }

    #[test]
    fn delete_takes_back_foundations_and_never_a_finished_building() {
        let me = PlayerId::PLAYER_1;
        let barracks = EntityType::Building(BuildingType::Barracks);
        let site = |id, owner| EntitySnapshot {
            construction: Some(0.4),
            ..entity(id, barracks, owner)
        };
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            entity(1, EntityType::Unit(UnitType::Citizen), me),
            // Finished, and nearly brought down.
            EntitySnapshot {
                health: Some((1, 1500)),
                ..entity(2, barracks, me)
            },
            site(3, me),
            site(4, PlayerId::PLAYER_2),
            site(5, me),
        ];
        let mut session = SimSession::default();
        session.current = Some(snapshot);
        let ids = |list: &[u64]| list.iter().map(|id| EntityId::new(*id)).collect::<Vec<_>>();
        let press = |selected: &[u64]| {
            let selection = SelectionState {
                selected: ids(selected),
                active_player: me,
            };
            delete_order(&session, &selection)
        };
        assert!(matches!(
            press(&[5, 3]),
            Some(GameCommand::CancelFoundation { sites }) if sites == ids(&[5, 3])
        ));
        // With units among them, only the foundation goes.
        assert!(matches!(
            press(&[1, 2, 3]),
            Some(GameCommand::CancelFoundation { sites }) if sites == ids(&[3])
        ));
        assert!(matches!(
            press(&[1, 2]),
            Some(GameCommand::Delete { entities }) if entities == ids(&[1])
        ));
        for spared in [&[2][..], &[4], &[]] {
            assert!(press(spared).is_none(), "{spared:?}");
        }
    }

    #[test]
    fn soldiers_go_into_a_castle_and_let_out_scholars_back_into_a_university() {
        let me = PlayerId::PLAYER_1;
        let data = sim::GameData::embedded();
        let def = |kind| data.building_defs.for_type(kind).unwrap();
        let citizen = entity(1, EntityType::Unit(UnitType::Citizen), me);
        let let_out = EntitySnapshot {
            vocation: Some(UnitType::Scholar),
            ..entity(2, EntityType::Unit(UnitType::Citizen), me)
        };
        let soldier = entity(3, EntityType::Unit(UnitType::Infantry), me);
        let barracks = entity(4, EntityType::Building(BuildingType::Barracks), me);

        let university = def(BuildingType::University);
        assert!(goes_inside(university, &let_out));
        assert!(!goes_inside(university, &citizen));
        assert!(!goes_inside(university, &soldier));
        assert!(!goes_inside(university, &barracks));

        let castle = def(BuildingType::Castle);
        assert!(goes_inside(castle, &soldier));
        assert!(!goes_inside(castle, &let_out));
        assert!(!goes_inside(castle, &citizen));

        // Nobody goes into a building that holds nobody.
        let farm = def(BuildingType::Farm);
        for unit in [&citizen, &let_out, &soldier] {
            assert!(!goes_inside(farm, unit));
        }
    }

    #[test]
    fn a_drag_takes_units_only_and_the_larger_of_soldiers_and_civilians() {
        let me = PlayerId::PLAYER_1;
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            entity(1, EntityType::Building(BuildingType::TownCenter), me),
            entity(2, EntityType::Unit(UnitType::Citizen), me),
            entity(3, EntityType::Unit(UnitType::Scout), me),
            entity(4, EntityType::Unit(UnitType::FishingBoat), me),
            entity(5, EntityType::Unit(UnitType::Infantry), me),
            entity(6, EntityType::Unit(UnitType::Archer), me),
            entity(7, EntityType::Building(BuildingType::Barracks), me),
        ];
        let ids = |list: &[u64]| list.iter().map(|id| EntityId::new(*id)).collect::<Vec<_>>();
        let pick = |boxed: &[u64]| box_pick(Some(&snapshot), &ids(boxed));

        // A scout and two soldiers against a citizen and a boat, and the
        // buildings never.
        assert_eq!(pick(&[1, 2, 3, 4, 5, 6, 7]), ids(&[3, 5, 6]));
        // A citizen and a boat against a soldier.
        assert_eq!(pick(&[2, 4, 6, 7]), ids(&[2, 4]));
        // As many of each: the army.
        assert_eq!(pick(&[2, 3]), ids(&[3]));
        // Only buildings: nothing.
        assert!(pick(&[1, 7]).is_empty());
        // Only one kind: all of it.
        assert_eq!(pick(&[4, 2]), ids(&[4, 2]));
        let previous = SelectionState {
            selected: ids(&[2, 3]),
            ..default()
        };
        let drag = |shift| drag_result(Some(&snapshot), &previous, &ids(&[1, 2, 3, 5, 6]), shift);
        assert_eq!(drag(false), ids(&[3, 5, 6]));
        assert_eq!(drag(true), ids(&[2, 3, 5, 6]));
        assert_eq!(previous.selected, ids(&[2, 3]));
    }

    #[test]
    fn aircraft_take_no_orders_themselves() {
        use sorties::tests::{airfield, squadron};
        let me = PlayerId::PLAYER_1;
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            airfield(1, 0.0),
            squadron(2, 1, shared::AirPhase::Raiding),
            entity(3, EntityType::Unit(UnitType::Infantry), me),
        ];
        let ids = |list: &[u64]| list.iter().map(|id| EntityId::new(*id)).collect::<Vec<_>>();
        // Nor are they caught up in a box drawn round soldiers, or deleted.
        assert_eq!(box_pick(Some(&snapshot), &ids(&[1, 2, 3])), ids(&[3]));
        assert!(box_pick(Some(&snapshot), &ids(&[2])).is_empty());
        assert_eq!(own_units(&snapshot, &ids(&[1, 2, 3]), me), ids(&[3]));
        let mut session = SimSession {
            info: Some(crate::session::MatchInfo::new(
                1,
                &shared::SkirmishSetup {
                    map: shared::MapKind::Open,
                    ..default()
                },
                default(),
            )),
            current: Some(snapshot),
            ..default()
        };
        let mut selection = SelectionState {
            selected: ids(&[1, 2]),
            ..default()
        };
        assert!(fighters_selected(&session, &selection).is_empty());
        // Selected, a squadron speaks for its base.
        assert_eq!(sorties::bases_selected(&session, &selection), ids(&[1]));
        assert_eq!(sorties::and_bases(&ids(&[2]), &ids(&[1])), ids(&[2, 1]));
        selection.selected = ids(&[2, 3]);
        assert_eq!(fighters_selected(&session, &selection), ids(&[3]));
        session.current = None;
        assert!(sorties::bases_selected(&session, &selection).is_empty());
    }
}
