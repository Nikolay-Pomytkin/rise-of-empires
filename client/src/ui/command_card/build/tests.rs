use super::*;
use crate::settings::{HudLayout, Settings};
use crate::ui::{bar_layout, hud_bar};
use egui::{Event, PointerButton, Pos2};

fn entries(category: BuildingCategory) -> Vec<Entry> {
    let data = sim::GameData::embedded();
    super::super::BUILD_MENU
        .iter()
        .filter_map(|&kind| {
            let def = data.building_defs.for_type(kind).unwrap();
            (def.category == category).then(|| Entry {
                kind,
                footprint: def.footprint,
                tile: Tile {
                    title: def.name.clone(),
                    tooltip: def.description.clone(),
                    price: Some(def.cost),
                    enabled: true,
                    ..Default::default()
                },
            })
        })
        .collect()
}

/// Press and release through the real command well and catalog layers.
/// A click anywhere in either panel must stay off the map.
fn press(
    ctx: &egui::Context,
    hud: &BarLayout,
    state: &BuildingPlacementState,
    entries: &[Entry],
    pos: Pos2,
    button: PointerButton,
) -> Option<Action> {
    let mode = if hud.map_slot.is_some() {
        HudLayout::Classic
    } else {
        HudLayout::Crown
    };
    let mut clicked = None;
    for down in [None, None, Some(true), Some(false)] {
        let mut events = vec![Event::PointerMoved(pos)];
        if let Some(pressed) = down {
            events.push(Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            events,
            ..Default::default()
        });
        hud_bar::show_panel(ctx, "test_card", hud.commands, mode, |ui, _| {
            clicked = show(ui, hud, state, entries, None);
        });
        if down == Some(true) {
            assert!(crate::ui::ui_wants_pointer(ctx), "click leaked at {pos:?}");
        }
        ctx.end_pass().drop_without_applying_deltas();
    }
    assert!(
        !ctx.egui_wants_keyboard_input(),
        "a build button kept the keyboard"
    );
    clicked
}

fn layout(mode: HudLayout, w: f32, h: f32) -> BarLayout {
    bar_layout(
        Rect::from_min_size(Pos2::ZERO, vec2(w, h)),
        &Settings {
            hud_layout: mode,
            ..Default::default()
        },
    )
}

#[test]
fn each_grid_slot_uses_its_own_building_in_both_huds() {
    for category in BuildingCategory::ALL {
        let list = entries(category);
        let state = BuildingPlacementState {
            category,
            ..Default::default()
        };
        for mode in [HudLayout::Crown, HudLayout::Classic] {
            let ctx = egui::Context::default();
            let hud = layout(mode, 1280., 720.);
            let inner = hud.commands.shrink2(hud_bar::WELL_MARGIN);
            let body = inner.with_min_y(inner.top() + (inner.height() * 0.23).clamp(20., 30.) + 6.);
            for (i, entry) in list.iter().enumerate() {
                let at = grid_cell(body, category, list.len(), i).center();
                assert_eq!(
                    press(&ctx, &hud, &state, &list, at, PointerButton::Primary),
                    Some(Action::Place(entry.kind))
                );
            }
        }
    }
}

#[test]
fn open_switch_tabs_inspect_pin_and_place_without_paging() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
    let civilian = entries(BuildingCategory::Civilian);
    let mut military = entries(BuildingCategory::Military);
    let castle = military
        .iter_mut()
        .find(|e| e.kind == BuildingType::Castle)
        .unwrap();
    castle.tile.enabled = false;
    castle.tile.pin = Some(false);
    for mode in [HudLayout::Crown, HudLayout::Classic] {
        let ctx = egui::Context::default();
        let hud = layout(mode, 1280., 720.);
        let mut state = BuildingPlacementState::default();
        let mut pins = Pins::default();
        let mut input = InputState::default();
        let open = hud.commands.right_top() + vec2(-28., 24.);
        let action = press(&ctx, &hud, &state, &civilian, open, PointerButton::Primary).unwrap();
        action.apply(&mut state, &mut pins, &mut input);
        assert_eq!(state.catalog_focus, Some(BuildingType::Farm));
        let panel = catalog_rect(screen, &hud, state.category);
        let tab = panel.center_top() + vec2(26., 25.);
        let action = press(&ctx, &hud, &state, &civilian, tab, PointerButton::Primary).unwrap();
        action.apply(&mut state, &mut pins, &mut input);
        assert_eq!(state.category, BuildingCategory::Military);
        assert!(state.catalog_focus.is_some());
        let panel = catalog_rect(screen, &hud, state.category);
        let castle = panel.left_top() + vec2(400., 140.);
        let action = press(
            &ctx,
            &hud,
            &state,
            &military,
            castle,
            PointerButton::Primary,
        )
        .unwrap();
        action.apply(&mut state, &mut pins, &mut input);
        assert!(state.placing.is_none());
        assert_eq!(state.catalog_focus, Some(BuildingType::Castle));
        let action = press(
            &ctx,
            &hud,
            &state,
            &military,
            castle,
            PointerButton::Secondary,
        )
        .unwrap();
        action.apply(&mut state, &mut pins, &mut input);
        assert!(pins.is_pinned(&Pin::Building(BuildingType::Castle)));
        let barracks = panel.left_top() + vec2(90., 80.);
        let action = press(
            &ctx,
            &hud,
            &state,
            &military,
            barracks,
            PointerButton::Primary,
        )
        .unwrap();
        action.apply(&mut state, &mut pins, &mut input);
        assert_eq!(state.placing, Some(BuildingType::Barracks));
        assert_eq!(state.category, BuildingCategory::Military);
        assert_eq!(state.catalog_focus, None);
    }
}

#[test]
fn catalog_stays_in_bounds_and_the_control_strip_remains_usable() {
    for size in [
        vec2(1600., 900.),
        vec2(1280., 720.),
        vec2(920., 620.),
        vec2(720., 480.),
        vec2(420., 340.),
    ] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        for mode in [HudLayout::Crown, HudLayout::Classic] {
            let hud = layout(mode, size.x, size.y);
            for category in BuildingCategory::ALL {
                let panel = catalog_rect(screen, &hud, category);
                assert!(screen.contains_rect(panel));
                if size.y >= 480. {
                    assert!(panel.bottom() <= hud.panel_top());
                }
            }
        }
    }
}

#[test]
fn final_wonder_is_selectable_at_720p_and_close_keeps_the_tab() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
    let list = entries(BuildingCategory::Wonder);
    let mut state = BuildingPlacementState {
        category: BuildingCategory::Wonder,
        catalog_focus: Some(BuildingType::GreatLibrary),
        ..Default::default()
    };
    for mode in [HudLayout::Crown, HudLayout::Classic] {
        let ctx = egui::Context::default();
        let hud = layout(mode, 1280., 720.);
        let panel = catalog_rect(screen, &hud, state.category);
        let open = hud.commands.right_top() + vec2(-22., 24.);
        state.catalog_focus = None;
        assert!(matches!(
            press(&ctx, &hud, &state, &list, open, PointerButton::Primary),
            Some(Action::Inspect(BuildingType::HangingGardens))
        ));
        state.catalog_focus = Some(BuildingType::HangingGardens);
        let last = panel.left_top() + vec2(400., 282.);
        assert_eq!(
            press(&ctx, &hud, &state, &list, last, PointerButton::Primary),
            Some(Action::Place(BuildingType::Cosmodrome))
        );
        let close = panel.right_top() + vec2(-31., 23.);
        let action = press(&ctx, &hud, &state, &list, close, PointerButton::Primary).unwrap();
        action.apply(&mut state, &mut Pins::default(), &mut InputState::default());
        assert_eq!(state.catalog_focus, None);
        assert_eq!(state.category, BuildingCategory::Wonder);
    }
}

#[test]
fn escape_closes_the_catalog_then_pauses() {
    use crate::game_state::{handle_pause_input, GameState};
    use crate::ui::{BattleNews, ChatBox, DevConsole};
    use bevy::prelude::*;
    let (mut app, _, _) = crate::camera::motion_tests::camera_app();
    app.insert_non_send(crate::session::SimSession::default())
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<crate::render::MatchArtLoading>()
        .init_resource::<crate::render::MoveMarkerQueue>()
        .init_resource::<InputState>()
        .init_resource::<crate::input::SelectionState>()
        .init_resource::<DevConsole>()
        .init_resource::<ChatBox>()
        .init_resource::<BattleNews>()
        .init_resource::<NextState<GameState>>()
        .insert_resource(BuildingPlacementState {
            category: BuildingCategory::Wonder,
            catalog_focus: Some(BuildingType::GreatLibrary),
            ..default()
        })
        .add_systems(
            Update,
            (handle_pause_input, crate::input::handle_pointer).chain(),
        );
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    let state = app.world().resource::<BuildingPlacementState>();
    assert_eq!(state.catalog_focus, None);
    assert_eq!(state.category, BuildingCategory::Wonder);
    assert!(matches!(
        app.world().resource::<NextState<GameState>>(),
        NextState::Unchanged
    ));
    app.update();
    assert!(matches!(
        app.world().resource::<NextState<GameState>>(),
        NextState::Pending(GameState::Paused)
    ));
}
