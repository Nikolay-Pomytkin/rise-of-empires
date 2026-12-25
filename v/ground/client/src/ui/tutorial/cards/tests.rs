use super::super::help::Snag;
use super::*;
use crate::settings::HudLayout;
use crate::ui;
use egui::{Event, Modifiers, PointerButton, Pos2};

/// Every painted card the tutorial can show.
fn pages() -> Vec<Page> {
    let parts = 0..PARTS.len();
    std::iter::once(Page::Invitation)
        .chain(parts.clone().map(Page::Welcome))
        // The last part ends with the match's own victory screen.
        .chain(parts.take(PARTS.len() - 1).map(Page::Finished))
        .collect()
}

/// Every step as it begins, with a gift, and with a gift and the longest
/// thing the card can say is in the way.
fn every_objective() -> impl Iterator<Item = Tutorial> {
    let given = ResourceBundle::new(1200, 1200, 1200);
    let plain = (0..STEPS.len()).map(on);
    let helped = (0..STEPS.len()).map(move |step| Tutorial { given, ..on(step) });
    let stuck = Tutorial {
        given,
        trouble: Some(Snag::NeedsTrack("science")),
        ..on(STEPS.len() - 1)
    };
    plain.chain(helped).chain([stuck])
}

/// On step `step`, in the part it belongs to.
fn on(step: usize) -> Tutorial {
    Tutorial {
        step,
        part: PARTS
            .iter()
            .position(|part| part.steps.contains(&step))
            .expect("every step is in a part"),
        rival: "north-west",
        site: "south-west",
        seen: Some((1, Facts::default())),
        ..Tutorial::default()
    }
}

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
    for page in pages() {
        let ctx = egui::Context::default();
        let size = vec2(1280., 720.);
        let draw = |events| {
            pass(&ctx, size, events, || {
                page.show(&ctx, Scene::Rome, None, None)
            })
        };
        let buttons = pass(&ctx, size, vec![], || {
            let words = page.words();
            footer(
                &Page::card(&words, Scene::Rome, None, None)
                    .layout(&ctx)
                    .unwrap(),
            )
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
    assert_eq!(Page::Welcome(1).shortcut(&keys), Some(Choice::Secondary));
    assert_eq!(Page::Finished(0).shortcut(&keys), Some(Choice::Primary));
    keys.clear();
    keys.press(KeyCode::Enter);
    assert_eq!(Page::Invitation.shortcut(&keys), Some(Choice::Primary));
    assert_eq!(Page::Welcome(0).shortcut(&keys), Some(Choice::Primary));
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
            for tutorial in every_objective() {
                let step = tutorial.step;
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
    let settings = Settings::default();
    for tutorial in every_objective() {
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
            let step = STEPS[tutorial.step].title;
            assert!(draw(press(skip, false)), "{step} {pin_bottom}");
        }
    }
}

#[test]
fn a_gift_is_listed_in_words() {
    let listed = |food, wood, stone| super::listed(&ResourceBundle::new(food, wood, stone));
    assert_eq!(listed(0, 0, 0), "");
    assert_eq!(listed(40, 0, 0), "40 food");
    assert_eq!(listed(40, 20, 0), "40 food and 20 wood");
    assert_eq!(listed(40, 20, 5), "40 food, 20 wood and 5 stone");
}

#[test]
fn the_corner_shows_how_far_along_a_step_is() {
    use super::super::facts::RivalCapital;
    use super::super::steps::{ARMY, MARCHED};
    let mut now = Facts {
        citizens: 9,
        tracks_needed: 3,
        soldiers: 16,
        marched: 5,
        units: [(UnitType::Infantry, 20), (UnitType::Archer, 1)].into(),
        rival_capital: Some(RivalCapital {
            at: (0., 0.),
            mine: false,
            health: 0.375,
            settles_in: None,
        }),
        ..Facts::default()
    };
    let shown = |goal, now: &Facts| count(goal, now).unwrap_or_default();
    // No more than is asked for, of each kind.
    assert_eq!(shown(Goal::Citizens(6), &now), "6 / 6");
    assert_eq!(shown(Goal::Army(ARMY), &now), "9 / 16");
    assert_eq!(shown(Goal::March(MARCHED), &now), "5 / 16");
    assert_eq!(shown(Goal::CapitalTaken, &now), "38%");
    assert_eq!(shown(Goal::Age(2), &now), "0 / 3");
    now.tracks_needed = 0;
    assert_eq!(shown(Goal::Age(2), &now), "");
    now.advancing = Some(0.5);
    assert_eq!(shown(Goal::Age(2), &now), "50%");
    let city = now.rival_capital.as_mut().unwrap();
    (city.mine, city.settles_in) = (true, Some(42));
    assert_eq!(shown(Goal::Victory, &now), "42 s");
}

#[test]
fn painted_cards_fit_a_short_window_without_clipping_text_or_actions() {
    let ctx = egui::Context::default();
    for size in [vec2(1280., 720.), vec2(720., 480.), vec2(420., 340.)] {
        pass(&ctx, size, vec![], || {
            for page in pages() {
                let words = page.words();
                let card = Page::card(&words, Scene::Rome, None, None);
                let layout = card.layout(&ctx).unwrap();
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
