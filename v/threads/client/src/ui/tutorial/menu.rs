//! The main menu's list of the tutorial's parts, on the same painted card. As
//! in the list of saves a click picks a part, and two or the button start it.
//! Those finished are ticked off.

use std::borrow::Cow;

use bevy::prelude::{ButtonInput, KeyCode};
use bevy_egui::egui::{self, pos2, vec2, Align2, FontId, Rect, Stroke, StrokeKind, TextureId, Ui};

use super::cards::footer;
use super::steps::PARTS;
use crate::settings::Settings;
use crate::ui::{
    guide_card::{Card, Layout, Style, MUTED, PALE, TEXT},
    main_menu::Scene,
    play_menu::frame,
    theme::{self, palette},
};

/// A part's row and the gap under it, at full scale.
const ROW: f32 = 60.;
const GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum Pick {
    /// Start the part with this index.
    Part(usize),
    Back,
}

fn done(settings: &Settings, part: usize) -> bool {
    settings
        .tutorial_done
        .iter()
        .any(|key| key == PARTS[part].key)
}

/// The part a player who has finished some goes on with: the first they
/// haven't, or the first of all once they have been through every one.
pub(in crate::ui) fn next_part(settings: &Settings) -> usize {
    (0..PARTS.len())
        .find(|&part| !done(settings, part))
        .unwrap_or(0)
}

fn card(scene: Scene, sheet: Option<TextureId>, picture: Option<TextureId>) -> Card<'static> {
    Card {
        style: Style::Painted(scene),
        frame: sheet,
        picture,
        kicker: format!("TUTORIAL  ·  {} PARTS", PARTS.len()),
        title: "Learn to lead an empire",
        lead: ["Start with any part: ", "a town is ready", " for each."].map(Cow::Borrowed),
        detail: "You can stop after every part and come back here for the next.".into(),
        note: None,
        body: PARTS.len() as f32 * (ROW + GAP),
    }
}

fn row(layout: &Layout, index: usize) -> Rect {
    let top = layout.body.top() + index as f32 * (ROW + GAP) * layout.scale;
    Rect::from_min_size(
        pos2(layout.body.left(), top),
        vec2(layout.body.width(), ROW * layout.scale),
    )
}

/// Show the parts over the menu, with `chosen` marked.
pub(in crate::ui) fn choose(
    ctx: &egui::Context,
    keys: &ButtonInput<KeyCode>,
    settings: &Settings,
    chosen: &mut usize,
    sheet: Option<TextureId>,
    (scene, picture): (Scene, Option<TextureId>),
) -> Option<Pick> {
    card(scene, sheet, picture)
        .show(ctx, "tutorial_parts", 0., |ui, layout| {
            let mut pick = None;
            for (index, part) in PARTS.iter().enumerate() {
                let r = row(layout, index);
                let response = frame::button(ui, r, part.name);
                if response.clicked() {
                    *chosen = index;
                }
                if response.double_clicked() {
                    pick = Some(Pick::Part(index));
                }
                paint_row(ui, r, layout.scale, index, *chosen == index, settings);
            }
            let r = footer(layout);
            let gap = 12. * layout.scale;
            let back = Rect::from_min_size(r.min, vec2((r.width() - gap) * 0.5, r.height()));
            let start = back.translate(vec2(back.width() + gap, 0.));
            if frame::action_button(ui, start, "Start", sheet, true, true) {
                pick = Some(Pick::Part(*chosen));
            }
            if frame::action_button(ui, back, "Back", sheet, false, true) {
                pick = Some(Pick::Back);
            }
            pick
        })
        .or_else(|| shortcut(keys, chosen))
}

/// The arrows move the mark, Enter starts the part it is on.
fn shortcut(keys: &ButtonInput<KeyCode>, chosen: &mut usize) -> Option<Pick> {
    let count = PARTS.len();
    if keys.just_pressed(KeyCode::ArrowDown) {
        *chosen = (*chosen + 1) % count;
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        *chosen = (*chosen + count - 1) % count;
    }
    if keys.just_pressed(KeyCode::Escape) {
        Some(Pick::Back)
    } else if keys.just_pressed(KeyCode::Enter) {
        Some(Pick::Part(*chosen))
    } else {
        None
    }
}

fn paint_row(ui: &Ui, row: Rect, s: f32, index: usize, chosen: bool, settings: &Settings) {
    let part = &PARTS[index];
    let numeral = ["I", "II", "III"].get(index).copied().unwrap_or_default();
    let p = ui.painter();
    let (fill, edge) = if chosen {
        (palette::GOLD.gamma_multiply(0.13), palette::GOLD_BRIGHT)
    } else {
        (palette::BUTTON, palette::GOLD.gamma_multiply(0.45))
    };
    p.rect(row, 3., fill, Stroke::new(1., edge), StrokeKind::Inside);
    let numeral = theme::display_galley(ui, numeral, 19. * s, 0., palette::GOLD_BRIGHT);
    let at = pos2(row.left() + 27. * s, row.center().y) - numeral.size() * 0.5;
    p.galley(at, numeral, palette::GOLD_BRIGHT);
    let left = row.left() + 54. * s;
    let ink = if chosen { PALE } else { TEXT };
    let name = theme::display_galley(ui, part.name, 17. * s, 0.3 * s, ink);
    p.galley(pos2(left, row.top() + 9. * s), name, ink);
    p.text(
        pos2(left, row.bottom() - 11. * s),
        Align2::LEFT_BOTTOM,
        part.about,
        FontId::proportional(13.5 * s),
        MUTED,
    );
    let corner = pos2(row.right() - 14. * s, row.top() + 18. * s);
    if done(settings, index) {
        let tick = Stroke::new(2. * s, palette::GOLD_BRIGHT);
        let at = |x: f32, y: f32| corner + vec2(x, y) * s;
        p.line_segment([at(-13., 0.), at(-8.5, 4.5)], tick);
        p.line_segment([at(-8.5, 4.5), at(0., -6.)], tick);
    } else {
        p.text(
            corner,
            Align2::RIGHT_CENTER,
            format!("{} min", part.minutes),
            FontId::proportional(13.5 * s),
            palette::GOLD,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_player_goes_on_with_the_first_part_they_have_not_finished() {
        let mut settings = Settings::default();
        assert_eq!(next_part(&settings), 0);
        settings.tutorial_done = vec!["basics".to_owned()];
        assert_eq!(next_part(&settings), 1);
        // The last one alone leaves the others to do.
        settings.tutorial_done = vec!["conquest".to_owned(), "from another version".to_owned()];
        assert_eq!(next_part(&settings), 0);
        settings.tutorial_done = PARTS.iter().map(|part| part.key.to_owned()).collect();
        assert_eq!(next_part(&settings), 0);
    }

    /// One pass with these events. Returns the pick and the part marked.
    fn pass(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        time: f64,
        chosen: &mut usize,
    ) -> Option<Pick> {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280., 720.))),
            time: Some(time),
            events,
            ..Default::default()
        });
        let keys = ButtonInput::default();
        let settings = Settings::default();
        let pick = choose(ctx, &keys, &settings, chosen, None, (Scene::Rome, None));
        ctx.end_pass().drop_without_applying_deltas();
        pick
    }

    #[test]
    fn a_click_marks_a_part_and_two_or_the_button_start_it() {
        let ctx = egui::Context::default();
        let mut chosen = 0;
        pass(&ctx, Vec::new(), 0.0, &mut chosen);
        pass(&ctx, Vec::new(), 0.1, &mut chosen);
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(1280., 720.))),
            ..Default::default()
        });
        let layout = card(Scene::Rome, None, None).layout(&ctx).unwrap();
        ctx.end_pass().drop_without_applying_deltas();
        let mut time = 1.0;
        let mut click = |pos: egui::Pos2, chosen: &mut usize| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            time += 0.1;
            pass(&ctx, vec![egui::Event::PointerMoved(pos)], time, chosen);
            pass(&ctx, vec![button(true)], time + 0.02, chosen);
            pass(&ctx, vec![button(false)], time + 0.04, chosen)
        };
        let last = PARTS.len() - 1;
        let at = row(&layout, last).center();
        assert_eq!((click(at, &mut chosen), chosen), (None, last));
        assert_eq!(click(at, &mut chosen), Some(Pick::Part(last)));
        let buttons = footer(&layout);
        let side = |x: f32| buttons.center() + vec2(buttons.width() * x, 0.);
        assert_eq!(click(row(&layout, 1).center(), &mut chosen), None);
        assert_eq!(click(side(0.25), &mut chosen), Some(Pick::Part(1)));
        assert_eq!(click(side(-0.25), &mut chosen), Some(Pick::Back));
    }

    #[test]
    fn every_part_fits_a_small_window() {
        let ctx = egui::Context::default();
        for size in [vec2(1280., 720.), vec2(800., 480.), vec2(420., 340.)] {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
                ..Default::default()
            });
            let layout = card(Scene::Rome, None, None).layout(&ctx).unwrap();
            assert!(ctx.content_rect().contains_rect(layout.panel), "{size}");
            let text = layout.lead.size().y + layout.detail.size().y;
            let top = layout.panel.top() + layout.header + text;
            assert!(row(&layout, 0).top() > top, "{size}");
            let last = row(&layout, PARTS.len() - 1);
            assert!(last.bottom() < footer(&layout).top(), "{size}");
            ctx.end_pass().drop_without_applying_deltas();
        }
    }

    #[test]
    fn the_keyboard_goes_round_the_parts_and_escape_goes_back() {
        let mut chosen = 0;
        let mut press = |key| {
            let mut keys = ButtonInput::default();
            keys.press(key);
            (shortcut(&keys, &mut chosen), chosen)
        };
        assert_eq!(press(KeyCode::ArrowUp), (None, PARTS.len() - 1));
        assert_eq!(press(KeyCode::ArrowDown), (None, 0));
        assert_eq!(press(KeyCode::ArrowDown), (None, 1));
        assert_eq!(press(KeyCode::Enter), (Some(Pick::Part(1)), 1));
        assert_eq!(press(KeyCode::Escape), (Some(Pick::Back), 1));
    }
}
