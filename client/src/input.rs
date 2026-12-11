//! Pointer input.
//!
//! Selection stays on the client. Orders become stamped commands on `SimSession`.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use shared::{BuildingType, EntityId, EntityType, GameCommand, PlayerId, RallyPoint};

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
            .add_systems(OnExit(GameState::InGame), cancel_right_press)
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
    /// The visible unit or building under the cursor, if any (not while the
    /// cursor is over the HUD).
    pub hovered: Option<EntityId>,
    /// An order armed by its key (or the command card), which the next
    /// left click on the map gives the selected soldiers.
    pub armed: Option<Armed>,
    /// The left press under way gave the armed order: letting it go
    /// selects nothing, so the soldiers it went to stay selected.
    pub order_press: bool,
    /// How long A has been held, in seconds: held to pan the camera, it
    /// doesn't arm an attack-move.
    pub a_held: f32,
    /// A right-button press on open ground with units selected, waiting
    /// for its release: a click there is a move, a drag a formation.
    pub right_press: Option<RightPress>,
    /// Where the pointer is (grid) while that press is dragged: the
    /// formation faces from the press toward it.
    pub formation_to: Option<Vec2>,
}

/// An order that waits for a click on the map to say where.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Armed {
    /// Go there, fighting what they meet on the way (A).
    AttackMove,
    /// Walk back and forth between where they stand and there (P).
    Patrol,
}

impl Armed {
    /// The order itself, for `units` and the place clicked.
    pub fn order(self, units: Vec<EntityId>, at: Vec2) -> GameCommand {
        match self {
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

    /// Its name, beside the pointer while it waits.
    pub fn label(self) -> &'static str {
        match self {
            Armed::AttackMove => "Attack-move",
            Armed::Patrol => "Patrol",
        }
    }
}

/// Where a right-button press began, on screen and on the grid.
#[derive(Clone, Copy, Debug)]
pub struct RightPress {
    pub screen: Vec2,
    pub grid: Vec2,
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
    /// The building type whose page of the build menu is open, if one is
    /// (the menu starts with the types).
    pub category: Option<shared::BuildingCategory>,
    /// Which page of that type's buildings is shown, when they need more
    /// than one (counted on, wrapping round; the menu clamps it).
    pub page: usize,
    /// Why the building can't go under the cursor, if it can't (water,
    /// overlap, cost). Updated every frame by the placement ghost.
    pub blocked: Option<String>,
    /// For a building that claims resource nodes (a lumber camp's trees):
    /// the ones it would claim under the cursor, highlighted on the map.
    pub claims: Vec<shared::EntityId>,
    /// Placing a wall: the border tile clicked first, where it starts. The
    /// second click is where it ends (`GameCommand::BuildWall`).
    pub wall_from: Option<(i32, i32)>,
    /// Placing a wall: how many pieces it would be, and its gates.
    pub wall_note: Option<String>,
}

const DRAG_THRESHOLD: f32 = 6.0;
/// Seconds A must be held for it to count as panning, not attack-move.
const PAN_HOLD: f32 = 0.25;
/// Arms a patrol for the selected soldiers. The command card shows it.
pub const PATROL_KEY: KeyCode = KeyCode::KeyP;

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
) {
    // A local match waiting for its art takes no orders: there is nothing
    // to see to give them by. Nor one held for its tips (`Tips::holds`).
    if (art_loading.0 || tips.holds()) && !session.remote {
        return;
    }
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

    let cursor = window.cursor_position();
    if let Some(cursor) = cursor {
        input_state.mouse_screen = Some(cursor);
        if let Ok(world) = camera.viewport_to_world_2d(camera_transform, cursor) {
            input_state.mouse_world = Some(world);
            input_state.mouse_grid = Some(screen_to_grid(world));
        }
    }
    input_state.hovered = match (cursor, input_state.mouse_world) {
        (Some(_), Some(world)) if !pointer_blocked => pick_kind(&visuals, world, |kind| {
            matches!(kind, EntityType::Unit(_) | EntityType::Building(_))
        }),
        _ => None,
    };

    // What has died or been destroyed drops out of the selection, and so
    // does whoever went aboard a ship or into a building: out of sight, it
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
    let fighters = fighters_selected(&session, &selection);
    if fighters.is_empty() {
        input_state.armed = None;
    }
    // A press that gave an armed order is over once the button is up,
    // wherever it was let go.
    if !mouse.pressed(MouseButton::Left) && !mouse.just_released(MouseButton::Left) {
        input_state.order_press = false;
    }

    if keyboard_blocked {
        // The UI owns the keys.
    } else if keyboard.just_pressed(KeyCode::Escape) && input_state.armed.is_some() {
        input_state.armed = None;
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.placing.is_some() {
        placement.placing = None;
    } else if keyboard.just_pressed(KeyCode::Escape) && placement.category.is_some() {
        // Back from a page of the build menu to the building types.
        placement.category = None;
    } else if keyboard.just_pressed(KeyCode::KeyS) && !selection.is_empty() {
        input_state.armed = None;
        session.enqueue(GameCommand::Stop {
            entities: selection.selected.clone(),
        });
    } else if DELETE_KEYS.iter().any(|&key| keyboard.just_pressed(key)) {
        let doomed = own_units_selected(&session, &selection);
        if !doomed.is_empty() {
            session.enqueue(GameCommand::Delete { entities: doomed });
        }
    } else if keyboard.just_pressed(KeyCode::KeyA)
        && !fighters.is_empty()
        && placement.placing.is_none()
    {
        input_state.armed = Some(Armed::AttackMove);
    } else if keyboard.just_pressed(PATROL_KEY)
        && !fighters.is_empty()
        && placement.placing.is_none()
    {
        input_state.armed = Some(Armed::Patrol);
    }
    // A is also the camera's pan-left key: held down to pan, it disarms
    // the attack-move it armed.
    if keyboard.pressed(KeyCode::KeyA) {
        input_state.a_held += time.delta_secs();
        if input_state.a_held > PAN_HOLD && input_state.armed == Some(Armed::AttackMove) {
            input_state.armed = None;
        }
    } else {
        input_state.a_held = 0.0;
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
                    None => (press.grid, None),
                };
                session.enqueue(GameCommand::Move {
                    entities: selection.selected.clone(),
                    target_x: target.x,
                    target_z: target.y,
                    facing,
                });
                if facing.is_none() {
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

    if mouse.just_pressed(MouseButton::Left) {
        if let Some(armed) = input_state.armed.take() {
            if let Some(grid) = input_state.mouse_grid {
                session.enqueue(armed.order(fighters.clone(), grid));
                move_markers.0.push(grid);
            }
            input_state.order_press = true;
            return;
        }
    }

    if mouse.just_pressed(MouseButton::Left) {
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
                        let preview =
                            crate::render::walls::wall_preview(&session, me, Some(start), grid);
                        if preview.problem.is_none() && !preview.plan.is_empty() {
                            session.enqueue(GameCommand::BuildWall {
                                builders: selection.selected.clone(),
                                from: [start.0, start.1],
                                to: [end.0, end.1],
                            });
                            placement.placing = None;
                            placement.wall_from = None;
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        if let Some(building) = placement.placing {
            if let Some(grid) = input_state.mouse_grid {
                // Same rules the sim enforces; a refused site keeps placement
                // open so the player can pick another spot.
                let step = crate::render::placement_step(&session, Some(building), grid);
                if crate::render::placement_problem(
                    &session,
                    selection.active_player,
                    building,
                    step,
                )
                .is_some()
                {
                    return;
                }
                session.enqueue(GameCommand::Build {
                    // Every selected citizen helps; the sim ignores the rest.
                    builders: selection.selected.clone(),
                    building_type: building,
                    grid_x: step.x,
                    grid_z: step.y,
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

    if mouse.just_released(MouseButton::Left) && input_state.order_press {
        // The click that said where an armed order goes selects nothing.
        input_state.order_press = false;
    } else if mouse.just_released(MouseButton::Left) {
        let shift = keyboard.pressed(KeyCode::ShiftLeft) || keyboard.pressed(KeyCode::ShiftRight);
        let snapshot = session.current.clone();
        if input_state.dragging {
            if let (Some(start), Some(end)) = (input_state.drag_start, input_state.mouse_screen) {
                let mut boxed = Vec::new();
                for (visual, transform) in visuals.iter() {
                    if !visual.revealed
                        || matches!(visual.kind, EntityType::ResourceNode(_))
                        || !owned(snapshot.as_ref(), visual.sim_id, selection.active_player)
                    {
                        continue;
                    }
                    let center = visual.pick_center(transform.translation.truncate());
                    let Ok(screen) = camera.world_to_viewport(camera_transform, center.extend(0.0))
                    else {
                        continue;
                    };
                    if rect_contains(start, end, screen) && !boxed.contains(&visual.sim_id) {
                        boxed.push(visual.sim_id);
                    }
                }
                let mut picked = if shift && mine_only(snapshot.as_ref(), &selection) {
                    selection.selected.clone()
                } else {
                    Vec::new()
                };
                for id in box_pick(snapshot.as_ref(), &boxed) {
                    if !picked.contains(&id) {
                        picked.push(id);
                    }
                }
                selection.select(picked);
            }
        } else if let Some(world) = input_state.mouse_world {
            if let Some(id) =
                pick_closest(&visuals, snapshot.as_ref(), selection.active_player, world)
            {
                if shift && mine_only(snapshot.as_ref(), &selection) {
                    selection.add(id);
                } else {
                    selection.select(vec![id]);
                }
            } else if let Some(enemy) = pick_kind(&visuals, world, |kind| {
                matches!(kind, EntityType::Unit(_) | EntityType::Building(_))
            })
            .filter(|id| enemy_of(snapshot.as_ref(), *id, me))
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
    // Only what is the player's own takes orders.
    if mouse.just_pressed(MouseButton::Right)
        && !selection.is_empty()
        && mine_only(session.current.as_ref(), &selection)
    {
        let snapshot = session.current.clone();
        // Only buildings that train units selected: right click sets their
        // rally point instead of ordering anyone.
        let trainers = trainers_only(&session, &selection);
        if !trainers.is_empty() {
            if let (Some(world), Some(grid)) = (input_state.mouse_world, input_state.mouse_grid) {
                let target = pick_kind(&visuals, world, |kind| {
                    matches!(kind, EntityType::Building(_))
                })
                .filter(|id| owned(snapshot.as_ref(), *id, selection.active_player));
                for building in trainers {
                    let rally = match target {
                        // Right click the building itself to clear its rally point.
                        Some(id) if id == building => None,
                        Some(id) => Some(RallyPoint::Building(id)),
                        None => Some(RallyPoint::Ground {
                            x: grid.x,
                            z: grid.y,
                        }),
                    };
                    session.enqueue(GameCommand::SetRally { building, rally });
                }
                if target.is_none() {
                    move_markers.0.push(grid);
                }
            }
            return;
        }
        if let Some(world) = input_state.mouse_world {
            // Right click a fish site with fishing boats: they go fishing
            // (anyone else selected goes there).
            let fish = pick_kind(&visuals, world, |kind| {
                kind == EntityType::ResourceNode(shared::ResourceType::Food)
            });
            let (boats, others): (Vec<EntityId>, Vec<EntityId>) =
                selection.selected.iter().partition(|id| {
                    snapshot.as_ref().is_some_and(|s| {
                        s.entities.iter().any(|e| {
                            e.id == **id
                                && e.entity_type == EntityType::Unit(shared::UnitType::FishingBoat)
                        })
                    })
                });
            if let (Some(node), false) = (fish, boats.is_empty()) {
                session.enqueue(GameCommand::Fish { boats, node });
                if let (Some(grid), false) = (input_state.mouse_grid, others.is_empty()) {
                    session.enqueue(GameCommand::Move {
                        entities: others,
                        target_x: grid.x,
                        target_z: grid.y,
                        facing: None,
                    });
                }
                return;
            }
            // Right click a rare site with merchants: they camp there, once
            // the player's age shows what it is (anyone else selected goes
            // there).
            let merchants: Vec<EntityId> = selection
                .selected
                .iter()
                .copied()
                .filter(|id| is_merchant(snapshot.as_ref(), *id))
                .collect();
            let site = input_state.mouse_grid.and_then(|grid| {
                let info = session.info.as_ref()?;
                let site = crate::rare_sites::site_at(info, grid)?;
                let player = snapshot.as_ref()?.players.iter().find(|p| p.id == me)?;
                info.rare_revealed(&player.current_age.0, site.rare)
                    .then_some(site.id)
            });
            if let (Some(site), false) = (site, merchants.is_empty()) {
                let others: Vec<EntityId> = selection
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| !merchants.contains(id))
                    .collect();
                session.enqueue(GameCommand::Exploit { merchants, site });
                if let (Some(grid), false) = (input_state.mouse_grid, others.is_empty()) {
                    session.enqueue(GameCommand::Move {
                        entities: others,
                        target_x: grid.x,
                        target_z: grid.y,
                        facing: None,
                    });
                }
                return;
            }
            // Right click a rival's unit or building: attack it. Those that
            // can't fight stay where they are. A finished wonder can't be
            // attacked: a click on one is a move.
            let enemy = pick_kind(&visuals, world, |kind| {
                matches!(kind, EntityType::Unit(_) | EntityType::Building(_))
            })
            .filter(|id| enemy_of(snapshot.as_ref(), *id, me))
            .filter(|id| !finished_wonder(&session, snapshot.as_ref(), *id));
            if let Some(target) = enemy {
                session.enqueue(GameCommand::Attack {
                    entities: selection.selected.clone(),
                    target,
                });
                return;
            }
            // Right click one of your transports with land units selected:
            // they go aboard. Anyone else selected stays where they are.
            let ship = pick_kind(&visuals, world, |kind| matches!(kind, EntityType::Unit(_)))
                .filter(|id| owned(snapshot.as_ref(), *id, selection.active_player))
                .filter(|id| is_transport(&session, snapshot.as_ref(), *id));
            if let Some(ship) = ship {
                let boarders = boarders(&session, snapshot.as_ref(), &selection.selected);
                if !boarders.is_empty() {
                    session.enqueue(GameCommand::Board {
                        entities: boarders,
                        ship,
                    });
                    return;
                }
            }
            // Right click on one of your buildings: build it if unfinished,
            // otherwise work in it (or repair it, if damaged); soldiers go
            // into a finished castle. Anywhere else: move there.
            let own_building = pick_kind(&visuals, world, |kind| {
                matches!(kind, EntityType::Building(_))
            })
            .filter(|id| owned(snapshot.as_ref(), *id, selection.active_player));
            // A finished trade post (a market or town center) with caravans
            // selected: they trade with it (the sim pairs it with the post
            // nearest each in another city). Anyone else works there.
            let caravans = caravans_selected(&session, &selection);
            let trade_post = own_building.filter(|id| finished_trade_post(&session, *id));
            if let (Some(to), false) = (trade_post, caravans.is_empty()) {
                session.enqueue(GameCommand::Trade {
                    caravans: caravans.clone(),
                    to,
                });
                let others: Vec<EntityId> = selection
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| !caravans.contains(id))
                    .collect();
                if !others.is_empty() {
                    session.enqueue(GameCommand::Work {
                        entities: others,
                        building: to,
                    });
                }
            } else if let Some(building) = own_building {
                let (garrison, rest) =
                    garrison_split(&session, snapshot.as_ref(), building, &selection.selected);
                if !garrison.is_empty() {
                    session.enqueue(GameCommand::Garrison {
                        entities: garrison,
                        building,
                    });
                }
                if !rest.is_empty() {
                    session.enqueue(GameCommand::Work {
                        entities: rest,
                        building,
                    });
                }
            } else if let Some((grid, loaded)) = input_state.mouse_grid.and_then(|grid| {
                // Right click land with transports that carry anyone: they
                // sail there and put them ashore. The rest move there.
                let land = session
                    .info
                    .as_ref()
                    .is_some_and(|info| info.map().is_land(grid.x, grid.y));
                let loaded = loaded_transports(&session, snapshot.as_ref(), &selection.selected);
                (land && !loaded.is_empty()).then_some((grid, loaded))
            }) {
                for &ship in &loaded {
                    session.enqueue(GameCommand::Unload {
                        ship,
                        target_x: grid.x,
                        target_z: grid.y,
                    });
                }
                let others: Vec<EntityId> = selection
                    .selected
                    .iter()
                    .copied()
                    .filter(|id| !loaded.contains(id))
                    .collect();
                if !others.is_empty() {
                    session.enqueue(GameCommand::Move {
                        entities: others,
                        target_x: grid.x,
                        target_z: grid.y,
                        facing: None,
                    });
                }
                move_markers.0.push(grid);
            } else if let (Some(grid), Some(screen)) =
                (input_state.mouse_grid, input_state.mouse_screen)
            {
                // Sent when the button is let go: a move, or a formation
                // if it is dragged first.
                input_state.right_press = Some(RightPress { screen, grid });
                input_state.formation_to = None;
            }
        }
    }
}

fn draw_drag_box(mut contexts: EguiContexts, input: Res<InputState>) {
    if let Some(armed) = input.armed {
        draw_armed_cursor(&mut contexts, &input, armed);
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
    let rect = egui::Rect::from_two_pos(egui::pos2(start.x, start.y), egui::pos2(end.x, end.y));
    egui::Area::new(egui::Id::new("selection_drag"))
        .fixed_pos(egui::pos2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.painter().rect_stroke(
                rect,
                2.0,
                egui::Stroke::new(1.5_f32, egui::Color32::from_rgb(90, 220, 120)),
                egui::StrokeKind::Outside,
            );
            ui.painter().rect_filled(
                rect,
                2.0,
                egui::Color32::from_rgba_premultiplied(80, 200, 100, 40),
            );
        });
}

/// A ring at the cursor while an order is armed, with its name: red for an
/// attack-move, gold for a patrol.
fn draw_armed_cursor(contexts: &mut EguiContexts, input: &InputState, armed: Armed) {
    let (Some(at), Ok(ctx)) = (input.mouse_screen, contexts.ctx_mut()) else {
        return;
    };
    let centre = egui::pos2(at.x, at.y);
    let colour = match armed {
        Armed::AttackMove => egui::Color32::from_rgb(230, 70, 60),
        Armed::Patrol => egui::Color32::from_rgb(236, 196, 92),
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
            painter.text(
                centre + egui::vec2(18.0, 14.0),
                egui::Align2::LEFT_TOP,
                armed.label(),
                egui::FontId::proportional(13.0),
                colour,
            );
        });
}

/// Whether `id` is a merchant in `snapshot`.
fn is_merchant(snapshot: Option<&shared::WorldSnapshot>, id: EntityId) -> bool {
    snapshot.is_some_and(|s| {
        s.entities
            .iter()
            .any(|e| e.id == id && e.entity_type == EntityType::Unit(shared::UnitType::Merchant))
    })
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
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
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

/// The keys that delete the selected units: Delete, and Backspace, which is
/// what a Mac keyboard's delete key sends.
const DELETE_KEYS: [KeyCode; 2] = [KeyCode::Delete, KeyCode::Backspace];

/// The selected units of the player's own, which they may delete.
pub fn own_units_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    session.current.as_ref().map_or_else(Vec::new, |snapshot| {
        own_units(snapshot, &selection.selected, selection.active_player)
    })
}

/// Which of `selected` are units of `player`'s out on the map (not inside
/// a building), in the order selected.
fn own_units(
    snapshot: &shared::WorldSnapshot,
    selected: &[EntityId],
    player: PlayerId,
) -> Vec<EntityId> {
    selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|e| e.owner == Some(player) && e.inside.is_none())
        .filter(|e| matches!(e.entity_type, EntityType::Unit(_)))
        .map(|e| e.id)
        .collect()
}

/// The selected units of the player's own that are sent to fight:
/// soldiers and galleys (citizens only strike back).
pub fn fighters_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    selection
        .selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|e| e.owner == Some(selection.active_player))
        // Soldiers and galleys: citizens fight back, but aren't sent to.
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

/// The player's own selected units that trade (caravans).
fn caravans_selected(session: &SimSession, selection: &SelectionState) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    selection
        .selected
        .iter()
        .filter_map(|id| snapshot.entities.iter().find(|e| e.id == *id))
        .filter(|e| e.owner == Some(selection.active_player))
        .filter(|e| match e.entity_type {
            EntityType::Unit(unit) => info.unit_def(unit).is_some_and(|def| def.trades),
            _ => false,
        })
        .map(|e| e.id)
        .collect()
}

/// Whether `id` is a transport (a ship that carries land units).
fn is_transport(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    id: EntityId,
) -> bool {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), snapshot) else {
        return false;
    };
    snapshot
        .entities
        .iter()
        .find(|e| e.id == id)
        .is_some_and(|e| match e.entity_type {
            EntityType::Unit(unit) => info.unit_def(unit).is_some_and(|def| def.is_transport()),
            _ => false,
        })
}

/// Those of `selected` that may go aboard a transport: land units.
fn boarders(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    selected: &[EntityId],
) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), snapshot) else {
        return Vec::new();
    };
    selected
        .iter()
        .copied()
        .filter(|id| {
            snapshot
                .entities
                .iter()
                .find(|e| e.id == *id)
                .is_some_and(|e| match e.entity_type {
                    EntityType::Unit(unit) => info.unit_def(unit).is_some_and(|def| def.boards()),
                    _ => false,
                })
        })
        .collect()
}

/// Those of `selected` that are transports with anyone aboard.
fn loaded_transports(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    selected: &[EntityId],
) -> Vec<EntityId> {
    let Some(snapshot) = snapshot else {
        return Vec::new();
    };
    selected
        .iter()
        .copied()
        .filter(|id| is_transport(session, Some(snapshot), *id))
        .filter(|id| snapshot.entities.iter().any(|e| e.inside == Some(*id)))
        .collect()
}

/// Whether `id` is a finished building caravans trade at (a market or a
/// town center; a captured one once it has assimilated).
fn finished_trade_post(session: &SimSession, id: EntityId) -> bool {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return false;
    };
    snapshot
        .entities
        .iter()
        .find(|e| e.id == id)
        .is_some_and(|e| match e.entity_type {
            EntityType::Building(kind) => {
                e.construction.is_none()
                    && e.assimilating.is_none()
                    && info.building_def(kind).is_some_and(|d| d.trade_post)
            }
            _ => false,
        })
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
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .and_then(|entity| entity.owner)
        .is_some_and(|owner| owner != player && !owner.is_neutral())
}

/// Whether `id` is a finished wonder, which nobody can attack.
fn finished_wonder(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    id: EntityId,
) -> bool {
    let Some(entity) = snapshot.and_then(|s| s.entities.iter().find(|e| e.id == id)) else {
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

/// `selected` split into those that go into `building` (it is finished and
/// settled), and the rest: its garrison, if it holds one and admits their
/// type, or the citizens let out of such a building who go back to work
/// inside it (scholars into a university).
fn garrison_split(
    session: &SimSession,
    snapshot: Option<&shared::WorldSnapshot>,
    building: EntityId,
    selected: &[EntityId],
) -> (Vec<EntityId>, Vec<EntityId>) {
    let find = |id: EntityId| snapshot.and_then(|s| s.entities.iter().find(|e| e.id == id));
    let def = find(building)
        .filter(|e| e.construction.is_none() && e.assimilating.is_none())
        .and_then(|e| match e.entity_type {
            EntityType::Building(kind) => session.info.as_ref()?.building_def(kind),
            _ => None,
        });
    let Some(def) = def else {
        return (Vec::new(), selected.to_vec());
    };
    selected
        .iter()
        .partition(|id| find(**id).is_some_and(|unit| goes_inside(def, unit)))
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
        .and_then(|snapshot| snapshot.entities.iter().find(|entity| entity.id == id))
        .and_then(|entity| entity.owner)
        == Some(player)
}

/// Which of the things in a drag's box it selects: units only, never a
/// building, and of the army (soldiers and scouts) and everyone else
/// (citizens, boats, caravans) only the larger group, the army when there
/// are as many of each.
fn box_pick(snapshot: Option<&shared::WorldSnapshot>, boxed: &[EntityId]) -> Vec<EntityId> {
    let (soldiers, others): (Vec<_>, Vec<_>) = boxed
        .iter()
        .filter_map(|id| {
            let entity = snapshot?.entities.iter().find(|entity| entity.id == *id)?;
            match entity.entity_type {
                EntityType::Unit(unit) => Some((*id, unit)),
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

fn pick_closest(
    visuals: &Query<(&SimVisual, &Transform)>,
    snapshot: Option<&shared::WorldSnapshot>,
    player: PlayerId,
    world: Vec2,
) -> Option<EntityId> {
    let mut best: Option<(EntityId, f32)> = None;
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
        if best.is_none_or(|(_, best_d)| distance < best_d) {
            best = Some((visual.sim_id, distance));
        }
    }
    best.map(|(id, _)| id)
}

/// The nearest thing under the cursor that `pred` likes the kind of: a
/// unit, a building, or one of the map's resource nodes (a fish site).
fn pick_kind(
    visuals: &Query<(&SimVisual, &Transform)>,
    world: Vec2,
    pred: impl Fn(EntityType) -> bool,
) -> Option<EntityId> {
    let mut best: Option<(EntityId, f32)> = None;
    for (visual, transform) in visuals.iter() {
        // Things hidden in the fog can't be targeted.
        if !visual.revealed || !pred(visual.kind) {
            continue;
        }
        let Some(distance) = visual.pick_distance(transform.translation.truncate(), world) else {
            continue;
        };
        if best.is_none_or(|(_, best_d)| distance < best_d) {
            best = Some((visual.sim_id, distance));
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
    fn land_units_board_a_transport_and_a_loaded_one_is_sent_to_unload() {
        let me = PlayerId::PLAYER_1;
        let mut session = crate::session::SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &shared::SkirmishSetup::default(),
        );
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![
            entity(1, EntityType::Unit(UnitType::Transport), me),
            entity(2, EntityType::Unit(UnitType::Transport), me),
            entity(3, EntityType::Unit(UnitType::Infantry), me),
            entity(4, EntityType::Unit(UnitType::Catapult), me),
            entity(5, EntityType::Unit(UnitType::Warship), me),
            entity(6, EntityType::Building(BuildingType::Barracks), me),
            EntitySnapshot {
                inside: Some(EntityId::new(2)),
                ..entity(7, EntityType::Unit(UnitType::Cavalry), me)
            },
        ];
        let ids = |ids: &[u64]| ids.iter().map(|&id| EntityId::new(id)).collect::<Vec<_>>();
        let all = ids(&[1, 2, 3, 4, 5, 6]);
        assert!(is_transport(&session, Some(&snapshot), EntityId::new(1)));
        assert!(!is_transport(&session, Some(&snapshot), EntityId::new(5)));
        // Soldiers and siege engines go aboard; ships and buildings don't.
        assert_eq!(boarders(&session, Some(&snapshot), &all), ids(&[3, 4]));
        // Only the transport with someone aboard is sent to unload.
        assert_eq!(
            loaded_transports(&session, Some(&snapshot), &all),
            ids(&[2])
        );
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
    }
}
