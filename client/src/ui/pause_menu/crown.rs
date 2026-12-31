//! Crown's frame and icons share one sheet (tools/art/pause.svg). Button
//! labels, match details, focus and hit testing all stay in egui.

use crate::ui::theme::{self, palette};
use bevy_egui::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Stroke, TextureId};

const WIDTH: f32 = 386.;
const INSET: f32 = 30.;
const HEADER: f32 = 153.;
const GOLD: Color32 = Color32::from_rgb(225, 177, 91);
const CREAM: Color32 = Color32::from_rgb(248, 231, 197);
const CORAL: Color32 = Color32::from_rgb(237, 160, 140);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    Single,
    Conquest,
    Tutorial,
    Multiplayer,
    Replay,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
// In icon order in pause.svg. Confirm reuses the flag.
#[repr(u8)]
pub(super) enum Action {
    Resume,
    Quick,
    Save,
    Load,
    Settings,
    Resign,
    Leave,
    Exit,
    Cancel,
    Confirm,
    Feedback,
}

impl Action {
    fn label(self, mode: Mode) -> &'static str {
        match self {
            Self::Resume if mode == Mode::Replay => "Resume Replay",
            Self::Resume => "Resume Game",
            Self::Quick => "Quick Save",
            Self::Save => "Save Game",
            Self::Load => "Load Game",
            Self::Settings => "Settings",
            Self::Feedback => "Feedback",
            Self::Resign | Self::Confirm => "Resign",
            Self::Leave if mode == Mode::Conquest => "Save & Leave",
            Self::Leave if mode == Mode::Replay => "Leave Replay",
            Self::Leave if mode == Mode::Multiplayer => "Leave Match",
            Self::Leave => "Main Menu",
            Self::Exit => "Exit Game",
            Self::Cancel => "Cancel",
        }
    }
}

pub(super) struct Menu<'a> {
    pub mode: Mode,
    pub desktop: bool,
    pub can_resign: bool,
    pub confirming: bool,
    pub autosave: bool,
    pub empire: &'a str,
    pub map: &'a str,
    pub clock: String,
}

struct Layout {
    panel: Rect,
    rows: Vec<(Action, Rect)>,
    divider: Option<Rect>,
    scale: f32,
    sy: f32,
}

impl Menu<'_> {
    fn layout(&self, screen: Rect) -> Layout {
        use Action::*;
        let mut rows = Vec::with_capacity(9);
        let mut y = HEADER;
        let mut add = |action, gap: f32, height: f32| {
            y += gap;
            rows.push((
                action,
                Rect::from_min_size(pos2(INSET, y), vec2(WIDTH - 2. * INSET, height)),
            ));
            y += height;
        };
        if self.confirming {
            add(Confirm, 120., 52.);
            add(Cancel, 12., 46.);
        } else {
            add(Resume, 0., 52.);
            if matches!(self.mode, Mode::Single | Mode::Conquest | Mode::Tutorial) {
                add(Quick, 9., 45.);
                add(Save, 0., 45.);
                add(Load, 0., 45.);
                add(Settings, 0., 45.);
            } else {
                add(Settings, 9., 45.);
            }
            add(Feedback, 0., 45.);
            if self.can_resign {
                add(Resign, 25., 43.);
            }
            add(Leave, if self.can_resign { 0. } else { 25. }, 43.);
            if self.desktop {
                add(Exit, 0., 43.);
            }
        }

        let height = y + 16.;
        // Short windows lose vertical padding before the type shrinks.
        let sy = ((screen.height() - 18.) / height).clamp(0.01, 1.);
        let scale = ((screen.width() - 20.) / WIDTH)
            .clamp(0.01, 1.)
            .min(sy * 1.08);
        let sy = sy.min(scale);
        // Clear the portrait when there is room without crowding the lower edge.
        let margin = (screen.height() - height * sy) * 0.5;
        let offset = (crate::ui::top_bar_depth(screen.width()) + 14. - margin)
            .clamp(0., (margin - 60.).clamp(0., 22.));
        let panel = Rect::from_center_size(
            screen.center() + vec2(0., offset),
            vec2(WIDTH * scale, height * sy),
        );
        let map = egui::emath::RectTransform::from_to(
            Rect::from_min_size(egui::Pos2::ZERO, vec2(WIDTH, height)),
            panel,
        );
        let mut divider = None;
        for (action, rect) in &mut rows {
            if *action == Feedback {
                divider = Some(map.transform_rect(Rect::from_min_size(
                    rect.left_bottom() + vec2(0., 10.),
                    vec2(rect.width(), 11.),
                )));
            }
            *rect = map.transform_rect(*rect);
        }
        Layout {
            panel,
            rows,
            divider,
            scale,
            sy,
        }
    }

    fn enabled(&self, action: Action) -> bool {
        self.mode != Mode::Tutorial || !matches!(action, Action::Quick | Action::Save)
    }

    pub(super) fn show(
        &self,
        ctx: &egui::Context,
        art: Option<TextureId>,
        note: Option<&(String, bool)>,
    ) -> Option<Action> {
        let screen = ctx.content_rect();
        let layout = self.layout(screen);
        let id = egui::Id::new("crown_pause");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 132))
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                let paint = Paint {
                    ui,
                    art,
                    scale: layout.scale,
                };
                paint.frame(&layout);
                paint.header(self, &layout, note);
                let default = if self.confirming {
                    Action::Cancel
                } else {
                    Action::Resume
                };
                let mut chosen = None;
                for &(action, rect) in &layout.rows {
                    let enabled = self.enabled(action);
                    let sense = if enabled {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    let response = ui.interact(rect, id.with(action), sense);
                    let label = action.label(self.mode);
                    response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label)
                    });
                    if action == default && ui.memory(|m| m.focused().is_none()) {
                        response.request_focus();
                    }
                    paint.button(action, label, &response, enabled);
                    if matches!(
                        action,
                        Action::Quick
                            | Action::Save
                            | Action::Load
                            | Action::Settings
                            | Action::Resign
                    ) || (action == Action::Leave && self.desktop)
                    {
                        ui.painter().hline(
                            rect.x_range(),
                            rect.bottom(),
                            Stroke::new(1., CREAM.gamma_multiply(0.1)),
                        );
                    }
                    if enabled && response.clicked() {
                        chosen = Some(action);
                    }
                    if !enabled {
                        response.on_hover_text("The tutorial can't be saved");
                    } else {
                        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                        match action {
                            Action::Quick if self.mode == Mode::Conquest => {
                                response.on_hover_text(
                                    "Update Continue with this campaign and battle.",
                                );
                            }
                            Action::Quick => {
                                response.on_hover_text(super::quick_save_hint(self.autosave));
                            }
                            Action::Resign => {
                                response.on_hover_text("Give up the match, as a defeat");
                            }
                            Action::Leave if self.mode == Mode::Replay => {
                                response.on_hover_text("Back to the match in your match history");
                            }
                            _ => {}
                        }
                    }
                }
                chosen
            })
            .inner
    }
}

struct Paint<'a> {
    ui: &'a egui::Ui,
    art: Option<TextureId>,
    scale: f32,
}

impl Paint<'_> {
    fn sprite(&self, dst: Rect, src: Rect, tint: Color32) {
        if let Some(texture) = self.art {
            theme::crown_sprite(self.ui.painter(), texture, dst, src, tint);
        }
    }

    fn frame(&self, layout: &Layout) {
        let r = layout.panel;
        let p = self.ui.painter();
        let s = self.scale;
        if self.art.is_none() {
            p.rect(
                r,
                4.,
                palette::INK,
                Stroke::new(1., GOLD),
                egui::StrokeKind::Inside,
            );
            return;
        }
        // Leave the crest, corners and shadow intact. Only the middle band stretches.
        let top = r.top() + 152. * layout.sy;
        let bottom = r.bottom() - 48. * s;
        for (a, b, y0, y1) in [
            (0., 176., r.top() - 24. * s, top),
            (176., 256., top, bottom),
            (256., 344., bottom, r.bottom() + 40. * s),
        ] {
            self.sprite(
                Rect::from_min_max(pos2(r.left() - 28. * s, y0), pos2(r.right() + 28. * s, y1)),
                Rect::from_min_max(pos2(0., a), pos2(442., b)),
                Color32::WHITE,
            );
        }
        if let Some(divider) = layout.divider {
            self.sprite(
                divider,
                Rect::from_min_size(pos2(8., 475.), vec2(326., 11.)),
                Color32::WHITE,
            );
        }
    }

    fn header(&self, menu: &Menu, layout: &Layout, note: Option<&(String, bool)>) {
        let title = match menu.mode {
            _ if menu.confirming => "Resign?",
            Mode::Replay => "Replay Paused",
            Mode::Multiplayer => "Match Menu",
            Mode::Conquest => "Conquest Paused",
            _ => "Game Paused",
        };
        let s = self.scale;
        let p = self.ui.painter();
        let panel = layout.panel;
        let sy = layout.sy;
        let at = |y| pos2(panel.center().x, panel.top() + y * sy);
        let galley = theme::display_galley(
            self.ui,
            title,
            34. * s,
            1.3 * s,
            Color32::from_rgb(255, 226, 169),
        );
        let title_pos = at(81.) - galley.size() * 0.5;
        p.galley_with_override_text_color(
            title_pos + vec2(0., 1.7 * s),
            galley.clone(),
            Color32::from_black_alpha(130),
        );
        p.galley(title_pos, galley, CREAM);
        // A toast must never obscure a button. In short windows it takes
        // the place of the match details, without moving any hit targets.
        if let Some((message, success)) =
            note.filter(|_| matches!(menu.mode, Mode::Single | Mode::Conquest) && !menu.confirming)
        {
            let screen = self.ui.ctx().content_rect();
            let below = screen.bottom() - panel.bottom() >= 60.;
            self.notice(
                if below {
                    screen.center_bottom() - vec2(0., 30.)
                } else {
                    at(123.)
                },
                message,
                *success,
                below,
            );
            if !below {
                return;
            }
        }
        if menu.mode == Mode::Multiplayer {
            let live = Color32::from_rgb(255, 183, 135);
            let text = format!("Match still running   {}", menu.clock);
            let rect = p.text(
                at(122.) + vec2(8. * s, 0.),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(18. * s),
                live,
            );
            let dot = rect.left_center() - vec2(13. * s, 0.);
            p.circle_filled(dot, 8. * s, live.gamma_multiply(0.17));
            p.circle_filled(dot, 4. * s, live);
        } else {
            let map = if menu.mode == Mode::Tutorial {
                "Tutorial"
            } else {
                menu.map
            };
            let fields = [menu.empire, map, menu.clock.as_str()];
            let parts = if menu.empire.is_empty() {
                &fields[1..]
            } else {
                &fields[..]
            };
            let color = Color32::from_rgb(222, 209, 183);
            // Draw the separators ourselves. The sans face has no diamond glyph.
            let gap = 24. * s;
            let mut size = 18. * s;
            let (labels, width) = loop {
                let labels: Vec<_> = parts
                    .iter()
                    .map(|part| {
                        p.layout_no_wrap((*part).to_owned(), FontId::proportional(size), color)
                    })
                    .collect();
                let width = labels.iter().map(|g| g.size().x).sum::<f32>()
                    + gap * (labels.len() - 1) as f32;
                if width <= 326. * s || size <= 12. * s {
                    break (labels, width);
                }
                size *= (322. * s / width).min(0.96);
            };
            let mut pen = at(122.) - vec2(width / 2., 0.);
            for (i, g) in labels.into_iter().enumerate() {
                if i > 0 {
                    theme::paint_diamond(p, pen + vec2(gap / 2., 0.), 2.8 * s, GOLD);
                    pen.x += gap;
                }
                let size = g.size();
                p.galley(pen - vec2(0., size.y / 2.), g, color);
                pen.x += size.x;
            }
        }
        if menu.confirming {
            let message = if menu.mode == Mode::Conquest {
                "Concede this battle and return to the campaign. Losing your capital ends the campaign."
            } else {
                "Your empire leaves the map and this counts as a defeat. You can watch if two or more rivals remain."
            };
            let mut job = egui::text::LayoutJob::simple(
                message.into(),
                FontId::proportional(19. * s),
                CREAM,
                326. * s,
            );
            job.halign = egui::Align::Center;
            let text = p.layout_job(job);
            p.galley(at(203.) - text.rect.center().to_vec2(), text, CREAM);
        }
    }

    fn button(&self, action: Action, label: &str, response: &egui::Response, enabled: bool) {
        use Action::*;
        let s = self.scale;
        let p = self.ui.painter();
        let r = response.rect;
        let primary = matches!(action, Resume | Confirm);
        let hot = enabled && (response.hovered() || response.has_focus());
        let down = enabled && response.is_pointer_button_down_on();
        let tint = |c: Color32| if enabled { c } else { c.gamma_multiply(0.42) };
        if primary {
            let confirm = action == Confirm;
            if self.art.is_some() {
                let y = if confirm { 416. } else { 352. };
                self.sprite(
                    r,
                    Rect::from_min_size(pos2(8., y), vec2(326., 52.)),
                    Color32::WHITE,
                );
            } else {
                p.rect_filled(
                    r,
                    3.,
                    if confirm {
                        Color32::from_rgb(132, 55, 44)
                    } else {
                        GOLD
                    },
                );
            }
            if response.hovered() {
                p.rect_filled(r, 3., Color32::from_white_alpha(30));
            }
        } else if hot {
            p.rect_filled(r, 2., GOLD.gamma_multiply(0.115));
        }
        if down {
            p.rect_filled(r, 2., Color32::from_black_alpha(40));
        }
        if response.has_focus() && self.ui.input(|i| i.focused) && action != Resume {
            p.rect_stroke(r, 2., Stroke::new(1., GOLD), egui::StrokeKind::Inside);
        }
        let text = match action {
            Resume => Color32::from_rgb(37, 28, 20),
            Resign => CORAL,
            _ if hot => palette::GOLD_BRIGHT,
            _ => CREAM,
        };
        let icon = if primary || action == Resign {
            text
        } else {
            GOLD
        };
        let center = r.center() + vec2(0., if down { s } else { 0. });
        let x = r.left() + 31. * s;
        let size = if primary {
            21.
        } else if matches!(action, Resign | Leave | Exit) {
            19.
        } else {
            20.
        };
        let g = theme::display_galley(self.ui, label, size * s, 0.55 * s, tint(text));
        let mut start = center - g.size() * 0.5;
        let mut icon_x = x;
        if action == Cancel {
            icon_x = start.x - 21. * s;
        } else if !primary {
            start.x = r.left() + 60. * s;
        }
        if primary {
            p.galley(start + vec2(0.55 * s, 0.), g.clone(), text);
        }
        p.galley(start, g, tint(text));
        if action == Feedback {
            // Speech bubble in the same gold line as the sheet icons.
            let at = pos2(icon_x, center.y);
            let line = Stroke::new(1.7 * s, icon);
            let bubble = Rect::from_center_size(at - vec2(0., 2.) * s, vec2(20., 14.) * s);
            p.rect_stroke(bubble, 3., line, egui::StrokeKind::Middle);
            p.line_segment([at + vec2(-2., 5.) * s, at + vec2(-6., 9.) * s], line);
            for x in [-5., 0., 5.] {
                p.circle_filled(at + vec2(x, -2.) * s, 1.2 * s, icon);
            }
        } else {
            let glyph = if action == Confirm { Resign } else { action };
            self.sprite(
                Rect::from_center_size(pos2(icon_x, center.y), vec2(23., 23.) * s),
                Rect::from_min_size(pos2(8. + 32. * glyph as u8 as f32, 488.), vec2(24., 24.)),
                tint(icon),
            );
        }
        if action == Resume {
            let color = text.gamma_multiply(0.8);
            let key = Rect::from_center_size(center + vec2(128. * s, 0.), vec2(40., 25.) * s);
            p.rect_stroke(key, 3., Stroke::new(1., color), egui::StrokeKind::Inside);
            p.text(
                key.center(),
                Align2::CENTER_CENTER,
                "Esc",
                FontId::proportional(16. * s),
                text,
            );
        } else if matches!(action, Save | Load | Settings | Feedback) {
            let at = pos2(r.right() - 25. * s, center.y);
            p.add(egui::Shape::line(
                vec![
                    at - vec2(4., 6.) * s,
                    at + vec2(2., 0.) * s,
                    at - vec2(4., -6.) * s,
                ],
                Stroke::new(1.25 * s, tint(text).gamma_multiply(0.6)),
            ));
        }
    }

    fn notice(&self, center: egui::Pos2, message: &str, success: bool, below: bool) {
        let p = self.ui.painter();
        let color = if success { palette::GOLD_BRIGHT } else { CORAL };
        let s = self.scale;
        let text = theme::wrapped_galley(
            self.ui,
            message,
            FontId::proportional(if below { 17. * s } else { 16. * s }),
            color,
            304. * s,
            2,
        );
        let icon = if success && self.art.is_some() {
            26. * s
        } else {
            0.
        };
        let rect = Rect::from_center_size(center, text.size() + vec2(icon + 24. * s, 10. * s));
        if below {
            p.rect(
                rect,
                4.,
                palette::INK_DEEP,
                Stroke::new(1., palette::GOLD_DIM),
                egui::StrokeKind::Inside,
            );
        }
        if icon > 0. {
            self.sprite(
                Rect::from_center_size(rect.left_center() + vec2(22. * s, 0.), vec2(21., 21.) * s),
                Rect::from_min_size(pos2(296., 488.), vec2(24., 24.)),
                palette::BONUS,
            );
        }
        if text.elided {
            self.ui
                .interact(rect, self.ui.id().with("save_note"), egui::Sense::hover())
                .on_hover_text(message);
        }
        p.galley(
            center + vec2(icon / 2., 0.) - text.size() * 0.5,
            text,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, Pos2};

    fn menu(mode: Mode, desktop: bool) -> Menu<'static> {
        Menu {
            mode,
            desktop,
            can_resign: matches!(mode, Mode::Single | Mode::Conquest | Mode::Multiplayer),
            confirming: false,
            autosave: true,
            empire: "Japanese Shogunate",
            map: "North–South",
            clock: "1:02:09".into(),
        }
    }

    #[test]
    fn match_controls_follow_the_session_and_platform() {
        use Action::*;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let actions = |m: &Menu| {
            m.layout(screen)
                .rows
                .into_iter()
                .map(|(action, _)| action)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            actions(&menu(Mode::Single, true)),
            [Resume, Quick, Save, Load, Settings, Feedback, Resign, Leave, Exit]
        );
        assert_eq!(
            actions(&menu(Mode::Conquest, false)),
            [Resume, Quick, Save, Load, Settings, Feedback, Resign, Leave]
        );
        assert_eq!(Leave.label(Mode::Conquest), "Save & Leave");
        assert_eq!(
            actions(&menu(Mode::Replay, false)),
            [Resume, Settings, Feedback, Leave]
        );
        let mut live = menu(Mode::Multiplayer, false);
        assert_eq!(actions(&live), [Resume, Settings, Feedback, Resign, Leave]);
        live.can_resign = false;
        assert_eq!(actions(&live), [Resume, Settings, Feedback, Leave]);
        let tutorial = menu(Mode::Tutorial, false);
        assert_eq!(
            actions(&tutorial),
            [Resume, Quick, Save, Load, Settings, Feedback, Leave]
        );
        assert!(!tutorial.enabled(Quick) && !tutorial.enabled(Save) && tutorial.enabled(Load));
    }

    #[test]
    fn controls_fit_and_do_not_overlap_at_maximum_ui_scale() {
        for size in [
            vec2(1280., 720.),
            vec2(1024., 600.) / 1.5,
            vec2(390., 720.),
            vec2(640., 360.),
        ] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            for mode in [
                Mode::Single,
                Mode::Conquest,
                Mode::Tutorial,
                Mode::Multiplayer,
                Mode::Replay,
            ] {
                for desktop in [true, false] {
                    let mut m = menu(mode, desktop);
                    for asking in [false, true] {
                        m.confirming = asking && m.can_resign;
                        let layout = m.layout(screen);
                        assert!(screen.contains_rect(layout.panel.expand(7.)));
                        let mut end = layout.panel.top();
                        for (_, r) in layout.rows {
                            assert!(
                                layout.panel.contains_rect(r)
                                    && r.top() >= end
                                    && r.height() >= 24.
                            );
                            end = r.bottom();
                        }
                    }
                }
            }
        }
    }

    fn frame(ctx: &egui::Context, menu: &Menu, events: Vec<Event>) -> Option<Action> {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            events,
            ..Default::default()
        });
        // The controls must also work before the sheet has downloaded.
        let result = menu.show(ctx, None, None);
        ctx.end_pass().drop_without_applying_deltas();
        result
    }

    fn key(key: Key) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn keyboard_skips_disabled_saves_and_defaults_to_cancel_on_confirmation() {
        let ctx = egui::Context::default();
        let mut m = menu(Mode::Tutorial, false);
        frame(&ctx, &m, vec![]);
        frame(&ctx, &m, vec![]);
        frame(&ctx, &m, vec![key(Key::ArrowDown)]);
        assert_eq!(frame(&ctx, &m, vec![key(Key::Enter)]), Some(Action::Load));
        m = menu(Mode::Multiplayer, false);
        m.confirming = true;
        frame(&ctx, &m, vec![]);
        frame(&ctx, &m, vec![]);
        assert_eq!(frame(&ctx, &m, vec![key(Key::Enter)]), Some(Action::Cancel));
    }

    #[test]
    fn clicking_resign_is_separate_from_confirming_it() {
        let ctx = egui::Context::default();
        let mut m = menu(Mode::Single, true);
        let click = |menu: &Menu, at: Action| {
            let rows = menu
                .layout(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)))
                .rows;
            let pos = rows
                .iter()
                .find(|(action, _)| *action == at)
                .unwrap()
                .1
                .center();
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(&ctx, menu, vec![Event::PointerMoved(pos)]);
            frame(&ctx, menu, vec![Event::PointerMoved(pos)]);
            assert_eq!(frame(&ctx, menu, vec![button(true)]), None);
            frame(&ctx, menu, vec![button(false)])
        };
        assert_eq!(click(&m, Action::Feedback), Some(Action::Feedback));
        assert_eq!(click(&m, Action::Resign), Some(Action::Resign));
        m.confirming = true;
        assert_eq!(click(&m, Action::Cancel), Some(Action::Cancel));
        assert_eq!(click(&m, Action::Confirm), Some(Action::Confirm));
    }
}
