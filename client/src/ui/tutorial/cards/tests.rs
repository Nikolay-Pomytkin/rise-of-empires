use super::*;
use crate::settings::HudLayout;
use crate::ui::{self, tutorial::Facts};
use egui::{Event, Modifiers, PointerButton, Pos2};

fn pass<T>(
    ctx: &egui::Context,
    size: egui::Vec2,
    events: Vec<Event>,
    draw: impl FnOnce() -> T,
) -> T {
    ctx.begin_pass(egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
        events,
        ..Default::default()
    });
    ui::limits::start_column(ctx, ui::top_bar::height(ctx));
    let result = draw();
    ctx.end_pass().drop_without_applying_deltas();
    result
}

fn press(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn both_choices_work_before_the_paintings_arrive() {
    for page in [Page::Invitation, Page::Welcome, Page::Finished] {
        let ctx = egui::Context::default();
        let size = vec2(1280., 720.);
        let draw = |events| {
            pass(&ctx, size, events, || {
                page.show(&ctx, Scene::Rome, None, None)
            })
        };
        let buttons = pass(&ctx, size, vec![], || {
            footer(&page.card(Scene::Rome, None, None).layout(&ctx).unwrap())
        });
        draw(vec![]);
        draw(vec![]);
        for (side, expected) in [(-1., Choice::Secondary), (1., Choice::Primary)] {
            let pos = buttons.center() + vec2(buttons.width() * side * 0.25, 0.);
            draw(vec![Event::PointerMoved(pos)]);
            assert_eq!(draw(press(pos, true)), None);
            assert_eq!(draw(press(pos, false)), Some(expected));
        }
        let away = pos2(45., 50.);
        draw(vec![Event::PointerMoved(away)]);
        pass(&ctx, size, press(away, true), || {
            assert_eq!(page.show(&ctx, Scene::Rome, None, None), None);
            assert!(ui::ui_wants_pointer(&ctx));
        });
        assert_eq!(draw(press(away, false)), None);
    }
}

#[test]
fn escape_declines_or_skips_but_never_abandons_the_finished_match() {
    let mut keys = ButtonInput::default();
    keys.press(KeyCode::Escape);
    assert_eq!(Page::Invitation.shortcut(&keys), Some(Choice::Secondary));
    assert_eq!(Page::Welcome.shortcut(&keys), Some(Choice::Secondary));
    assert_eq!(Page::Finished.shortcut(&keys), Some(Choice::Primary));
    keys.clear();
    keys.press(KeyCode::Enter);
    assert_eq!(Page::Invitation.shortcut(&keys), Some(Choice::Primary));
    assert_eq!(Page::Welcome.shortcut(&keys), Some(Choice::Primary));
}

#[test]
fn all_steps_clear_both_huds_and_only_the_card_claims_clicks() {
    let ctx = egui::Context::default();
    for hud_layout in [HudLayout::Crown, HudLayout::Classic] {
        let settings = Settings {
            hud_layout,
            ..Default::default()
        };
        for size in [vec2(1366., 768.), vec2(960., 600.), vec2(800., 480.)] {
            let hud = ui::bar_layout(Rect::from_min_size(Pos2::ZERO, size), &settings);
            for step in 0..STEPS.len() {
                let tutorial = Tutorial {
                    step,
                    rival: "north-west",
                    seen: Some((1, Facts::default())),
                    ..Tutorial::default()
                };
                let draw = |events| {
                    pass(&ctx, size, events, || {
                        let skip = objective(&ctx, &tutorial, &settings, None, None);
                        let end = ui::limits::below_column(&ctx, 0.) - 8.;
                        assert!(end > ui::top_bar::height(&ctx) + 80.);
                        assert!(
                            end <= hud.minimap.top().min(hud.panel_top()),
                            "{size} step {step} bottom {end}"
                        );
                        (skip, ui::ui_wants_pointer(&ctx), end)
                    })
                };
                draw(vec![]);
                let map = pos2(50., 210.);
                draw(vec![Event::PointerMoved(map)]);
                assert!(!draw(press(map, true)).1);
                let (_, _, end) = draw(press(map, false));
                let skip = pos2(size.x - 82., end - 21.);
                draw(vec![Event::PointerMoved(skip)]);
                assert!(draw(press(skip, true)).1);
                assert!(draw(press(skip, false)).0, "{size} step {step}");
            }
        }
    }
}

#[test]
fn the_objective_sits_below_one_pin_and_beside_a_full_column() {
    let ctx = egui::Context::default();
    let size = vec2(960., 600.);
    let tutorial = Tutorial::default();
    let settings = Settings::default();
    for (pin_bottom, skip_x) in [(156., 878.), (300., 590.)] {
        let draw = |events| {
            pass(&ctx, size, events, || {
                ui::limits::column_reaches(&ctx, pin_bottom);
                objective(&ctx, &tutorial, &settings, None, None)
            })
        };
        draw(vec![]);
        draw(vec![]);
        let skip = pos2(skip_x, ui::limits::below_column(&ctx, 0.) - 32.);
        draw(vec![Event::PointerMoved(skip)]);
        draw(press(skip, true));
        assert!(draw(press(skip, false)), "{pin_bottom}");
    }
}

#[test]
fn painted_cards_fit_a_short_window_without_clipping_text_or_actions() {
    let ctx = egui::Context::default();
    for size in [vec2(1280., 720.), vec2(720., 480.), vec2(420., 340.)] {
        pass(&ctx, size, vec![], || {
            for page in [Page::Invitation, Page::Welcome, Page::Finished] {
                let layout = page.card(Scene::Rome, None, None).layout(&ctx).unwrap();
                assert!(ctx.content_rect().contains_rect(layout.panel));
                assert!(layout.panel.contains_rect(footer(&layout)));
                assert!(!layout.lead.elided && !layout.detail.elided);
                assert!(
                    layout.lead.size().y + layout.detail.size().y + 10. * layout.scale
                        < layout.panel.height() - layout.header - layout.footer
                );
            }
        });
    }
}
