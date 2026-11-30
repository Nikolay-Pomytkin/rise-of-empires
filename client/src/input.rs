//! Pointer input.
//!
//! Selection stays on the client. Orders become stamped commands on `SimSession`.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use shared::{BuildingType, EntityId, EntityType, GameCommand, PlayerId};

use crate::game_state::GameState;
use crate::iso::screen_to_grid;
use crate::presentation::SimVisual;
use crate::session::SimSession;

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InputState>()
            .init_resource::<SelectionState>()
            .init_resource::<BuildingPlacementState>()
            .add_systems(Update, handle_pointer.run_if(in_state(GameState::InGame)))
            .add_systems(
                EguiPrimaryContextPass,
                draw_drag_box.run_if(in_state(GameState::InGame)),
            );
    }
}

#[derive(Resource, Default)]
pub struct InputState {
    pub left_held: bool,
    pub drag_start: Option<Vec2>,
    pub dragging: bool,
    pub mouse_screen: Option<Vec2>,
    /// Camera-plane position under the cursor.
    pub mouse_world: Option<Vec2>,
    /// Sim grid coordinate under the cursor (x, z).
    pub mouse_grid: Option<Vec2>,
}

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
    pub valid: bool,
}

const DRAG_THRESHOLD: f32 = 6.0;
const PICK_RADIUS: f32 = 36.0;
const GATHER_RADIUS: f32 = 42.0;

pub fn handle_pointer(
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
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };

    let (pointer_blocked, keyboard_blocked) = match egui.ctx_mut() {
        Ok(ctx) => (ctx.wants_pointer_input(), ctx.wants_keyboard_input()),
        Err(_) => (false, false),
    };

    if let Some(cursor) = window.cursor_position() {
        input_state.mouse_screen = Some(cursor);
        if let Ok(world) = camera.viewport_to_world_2d(camera_transform, cursor) {
            input_state.mouse_world = Some(world);
            input_state.mouse_grid = Some(screen_to_grid(world));
        }
    }

    if keyboard_blocked {
        // The UI owns the keys.
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.placing.is_some() {
        placement.placing = None;
    } else if keyboard.just_pressed(KeyCode::KeyS) && !selection.is_empty() {
        session.enqueue(GameCommand::Stop {
            entities: selection.selected.clone(),
        });
    }

    if pointer_blocked {
        input_state.left_held = false;
        input_state.dragging = false;
        input_state.drag_start = None;
        return;
    }

    if mouse.just_pressed(MouseButton::Left) {
        if let Some(building) = placement.placing {
            if let Some(grid) = input_state.mouse_grid {
                session.enqueue(GameCommand::Build {
                    builder: selection
                        .selected
                        .first()
                        .copied()
                        .unwrap_or(shared::EntityId::INVALID),
                    building_type: building,
                    tile_x: grid.x.round() as i32,
                    tile_z: grid.y.round() as i32,
                });
                placement.placing = None;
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

    if mouse.just_released(MouseButton::Left) {
        let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
        let snapshot = session.current.clone();
        if input_state.dragging {
            if let (Some(start), Some(end)) = (input_state.drag_start, input_state.mouse_screen) {
                let mut picked = if shift {
                    selection.selected.clone()
                } else {
                    Vec::new()
                };
                for (visual, transform) in visuals.iter() {
                    if !owned(snapshot.as_ref(), visual.sim_id, selection.active_player) {
                        continue;
                    }
                    if !selectable_kind(snapshot.as_ref(), visual.sim_id) {
                        continue;
                    }
                    let Ok(screen) =
                        camera.world_to_viewport(camera_transform, transform.translation)
                    else {
                        continue;
                    };
                    if rect_contains(start, end, screen) {
                        if !picked.contains(&visual.sim_id) {
                            picked.push(visual.sim_id);
                        }
                    }
                }
                selection.select(picked);
            }
        } else if let Some(world) = input_state.mouse_world {
            if let Some(id) = pick_closest(
                &visuals,
                snapshot.as_ref(),
                selection.active_player,
                world,
                PICK_RADIUS,
            ) {
                if shift {
                    selection.add(id);
                } else {
                    selection.select(vec![id]);
                }
            } else if !shift {
                selection.clear();
            }
        }
        input_state.left_held = false;
        input_state.dragging = false;
        input_state.drag_start = None;
    }

    if mouse.just_pressed(MouseButton::Right) && !selection.is_empty() {
        let snapshot = session.current.clone();
        if let Some(world) = input_state.mouse_world {
            if let Some(node) =
                pick_kind(&visuals, snapshot.as_ref(), world, GATHER_RADIUS, |kind| {
                    matches!(kind, EntityType::ResourceNode(_))
                })
            {
                session.enqueue(GameCommand::Gather {
                    entities: selection.selected.clone(),
                    node,
                });
            } else if let Some(grid) = input_state.mouse_grid {
                session.enqueue(GameCommand::Move {
                    entities: selection.selected.clone(),
                    target_x: grid.x,
                    target_z: grid.y,
                });
            }
        }
    }
}

fn draw_drag_box(mut contexts: EguiContexts, input: Res<InputState>) {
    if !input.dragging {
        return;
    }
    let (Some(start), Some(end)) = (input.drag_start, input.mouse_screen) else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let rect = egui::Rect::from_two_pos(egui::pos2(start.x, start.y), egui::pos2(end.x, end.y));
    egui::Area::new(egui::Id::new("selection_drag"))
        .fixed_pos(egui::pos2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.painter().rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.5, egui::Color32::from_rgb(90, 220, 120)),
                egui::StrokeKind::Outside,
            );
            ui.painter().rect_filled(
                rect,
                2.0,
                egui::Color32::from_rgba_premultiplied(80, 200, 100, 40),
            );
        });
}

fn rect_contains(a: Vec2, b: Vec2, point: Vec2) -> bool {
    let min_x = a.x.min(b.x);
    let max_x = a.x.max(b.x);
    let min_y = a.y.min(b.y);
    let max_y = a.y.max(b.y);
    point.x >= min_x && point.x <= max_x && point.y >= min_y && point.y <= max_y
}

fn owned(snapshot: Option<&shared::WorldSnapshot>, id: EntityId, player: PlayerId) -> bool {
    snapshot
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .and_then(|entity| entity.owner)
        == Some(player)
}

fn selectable_kind(snapshot: Option<&shared::WorldSnapshot>, id: EntityId) -> bool {
    snapshot
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .is_some_and(|entity| {
            matches!(
                entity.entity_type,
                EntityType::Unit(_) | EntityType::Building(_)
            )
        })
}

fn pick_closest(
    visuals: &Query<(&SimVisual, &Transform)>,
    snapshot: Option<&shared::WorldSnapshot>,
    player: PlayerId,
    world: Vec2,
    radius: f32,
) -> Option<EntityId> {
    let mut best: Option<(EntityId, f32)> = None;
    for (visual, transform) in visuals.iter() {
        if !owned(snapshot, visual.sim_id, player) || !selectable_kind(snapshot, visual.sim_id) {
            continue;
        }
        let point = transform.translation.truncate() + Vec2::Y * visual.pick_offset;
        let distance = point.distance(world);
        if distance <= radius && best.map(|(_, best_d)| distance < best_d).unwrap_or(true) {
            best = Some((visual.sim_id, distance));
        }
    }
    best.map(|(id, _)| id)
}

fn pick_kind(
    visuals: &Query<(&SimVisual, &Transform)>,
    snapshot: Option<&shared::WorldSnapshot>,
    world: Vec2,
    radius: f32,
    pred: impl Fn(EntityType) -> bool,
) -> Option<EntityId> {
    let mut best: Option<(EntityId, f32)> = None;
    for (visual, transform) in visuals.iter() {
        let kind = snapshot
            .and_then(|snapshot| {
                snapshot
                    .entities
                    .iter()
                    .find(|entity| entity.id == visual.sim_id)
            })
            .map(|entity| entity.entity_type);
        let Some(kind) = kind else {
            continue;
        };
        if !pred(kind) {
            continue;
        }
        let point = transform.translation.truncate() + Vec2::Y * visual.pick_offset;
        let distance = point.distance(world);
        if distance <= radius && best.map(|(_, best_d)| distance < best_d).unwrap_or(true) {
            best = Some((visual.sim_id, distance));
        }
    }
    best.map(|(id, _)| id)
}
