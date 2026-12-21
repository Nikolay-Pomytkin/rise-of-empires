//! Exercise both input paths with real egui passes before any assets arrive.
use super::*;
use crate::ui;
use egui::{Event, Modifiers, PointerButton, Pos2};

fn pass(ctx: &egui::Context, compact: bool, events: Vec<Event>) -> (Option<Action>, bool) {
    ctx.begin_pass(egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
        events,
        ..Default::default()
    });
    ui::limits::start_column(ctx, ui::top_bar::height(ctx));
    let panel = Panel {
        compact,
        ..Default::default()
    };
    let result = panel.show(ctx, 21, &Settings::default());
    let blocked = ui::ui_wants_pointer(ctx);
    ctx.end_pass().drop_without_applying_deltas();
    (result, blocked)
}

fn press(pos: Pos2, button: PointerButton, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn only_the_live_card_leaves_the_map_open_for_selection_and_orders() {
    let ctx = egui::Context::default();
    for compact in [true, false] {
        pass(&ctx, compact, vec![]);
        pass(&ctx, compact, vec![]);
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            for (pos, expected) in [(pos2(250., 240.), !compact), (pos2(1000., 190.), true)] {
                pass(&ctx, compact, vec![Event::PointerMoved(pos)]);
                assert_eq!(
                    pass(&ctx, compact, press(pos, button, true)).1,
                    expected,
                    "{compact:?} {pos:?} {button:?}"
                );
                pass(&ctx, compact, press(pos, button, false));
            }
        }
    }
}

#[test]
fn arrows_browse_only_in_single_player() {
    for compact in [true, false] {
        let ctx = egui::Context::default();
        pass(&ctx, compact, vec![]);
        for key in [egui::Key::ArrowLeft, egui::Key::ArrowRight] {
            let event = Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            assert_eq!(
                pass(&ctx, compact, vec![event]).0,
                (!compact).then_some(Action::Step(key == egui::Key::ArrowRight))
            );
        }
    }
}

#[test]
fn both_cards_work_while_art_is_loading() {
    for compact in [false, true] {
        let ctx = egui::Context::default();
        pass(&ctx, compact, vec![]);
        pass(&ctx, compact, vec![]);
        let (next, toggle, close) = if compact {
            (pos2(1232., 112.), pos2(965., 290.), pos2(1200., 290.))
        } else {
            (pos2(850., 300.), pos2(445., 513.), pos2(785., 513.))
        };
        for (pos, action) in [
            (next, Action::Step(true)),
            (next - vec2(43., 0.), Action::Step(false)),
            (toggle, Action::Toggle),
            (close, Action::Close),
        ] {
            pass(&ctx, compact, vec![Event::PointerMoved(pos)]);
            pass(&ctx, compact, press(pos, PointerButton::Primary, true));
            assert_eq!(
                pass(&ctx, compact, press(pos, PointerButton::Primary, false)).0,
                Some(action),
                "{compact} {pos:?}"
            );
            if compact {
                assert!(
                    !ctx.egui_wants_keyboard_input(),
                    "click must leave chat and hotkeys available"
                );
            }
        }
    }
}

#[test]
fn every_tip_fits_the_screen_and_clears_its_footer() {
    let ctx = egui::Context::default();
    for size in [vec2(1280., 720.), vec2(720., 480.), vec2(420., 340.)] {
        let screen = Rect::from_min_size(Pos2::ZERO, size);
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        });
        for compact in [true, false] {
            let panel = Panel {
                compact,
                ..Default::default()
            };
            for (index, tip) in TIPS.iter().enumerate() {
                let l = panel
                    .card(index, tip, &Settings::default())
                    .layout(&ctx)
                    .unwrap();
                assert!(
                    screen.contains_rect(l.panel),
                    "{} {:?} {:?}",
                    tip.title,
                    size,
                    l.panel
                );
                assert!(
                    l.lead.size().y + l.detail.size().y + 20. * l.scale
                        < l.panel.height() - l.header - l.footer
                );
                if compact && screen.height() >= 480. {
                    let hud = ui::bar_layout(screen, &Settings::default());
                    assert!(
                        l.panel.bottom() + 6. <= hud.panel_top().min(hud.minimap.top()),
                        "{}",
                        tip.title
                    );
                }
                for text in [l.lead, l.detail] {
                    assert!(!text.elided);
                    assert!(text.size().x <= l.panel.width() - 2. * l.inset + 1.);
                }
            }
        }
        ctx.end_pass().drop_without_applying_deltas();
    }
}

#[test]
fn only_a_map_click_queues_a_move_for_the_server() {
    use crate::{input, render, session::SimSession, ui::Tips};
    use bevy::prelude::{default, ButtonInput, MouseButton, Update, Vec2, Window};
    use bevy_egui::{EguiContext, PrimaryEguiContext};
    use shared::{EntityId, EntityType, GameCommand, PlayerId, UnitType, WorldSnapshot};
    let (mut app, window, camera) = crate::camera::motion_tests::camera_app();
    let mut session = SimSession::default();
    let player = PlayerId::PLAYER_1;
    session.start_remote(20, 1, &default(), player);
    let unit = EntityId(1);
    let mut snapshot = WorldSnapshot::new(10);
    snapshot.entities.push(crate::dev_capture::scene_piece(
        unit,
        player,
        EntityType::Unit(UnitType::Citizen),
        0.,
        0.,
    ));
    session.keyframe(snapshot);
    app.insert_non_send(session)
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<render::MatchArtLoading>()
        .init_resource::<render::MoveMarkerQueue>()
        .init_resource::<input::InputState>()
        .init_resource::<input::BuildingPlacementState>()
        .insert_resource(input::SelectionState {
            active_player: player,
            selected: vec![unit],
        })
        .add_systems(Update, input::handle_pointer);
    app.world_mut()
        .resource_mut::<Tips>()
        .offer(&Settings::default(), true);
    app.world_mut()
        .entity_mut(camera)
        .insert(PrimaryEguiContext);
    let ctx = app
        .world_mut()
        .get_mut::<EguiContext>(camera)
        .unwrap()
        .get_mut()
        .clone();
    let card = Panel {
        compact: true,
        ..default()
    };
    // Match the logical size of the 2x test camera. Settle hover first, then
    // send the same press and release through egui and Bevy.
    for (at, expected) in [(pos2(790., 181.), 0), (pos2(405., 325.), 1)] {
        app.world_mut()
            .get_mut::<Window>(window)
            .unwrap()
            .set_cursor_position(Some(Vec2::new(at.x, at.y)));
        for down in [None, None, Some(true), Some(false)] {
            let events = down.map_or_else(
                || vec![Event::PointerMoved(at)],
                |d| press(at, PointerButton::Secondary, d),
            );
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 800.))),
                events,
                ..default()
            });
            // The live Crown strip resets the right column before tips
            // and the player list reserve their space on each pass.
            ui::limits::start_column(&ctx, ui::top_bar::height(&ctx));
            card.show(&ctx, 21, &Settings::default());
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.clear();
            match down {
                Some(true) => mouse.press(MouseButton::Right),
                Some(false) => mouse.release(MouseButton::Right),
                None => {}
            }
            app.update();
            ctx.end_pass().drop_without_applying_deltas();
        }
        let orders = &app.world().non_send::<SimSession>().outgoing;
        assert_eq!(orders.len(), expected);
    }
    assert!(
        matches!(&app.world().non_send::<SimSession>().outgoing[..], [GameCommand::Move{entities,..}] if entities == &[unit])
    );
}
