//! Only the list scrolls. Leave the name, current question and actions
//! visible even with Large UI in a small window.

use super::{clean_name, key_of, Action, Asking, SaveHeader, SaveReport, SavesMenu, SavesMode};
use crate::save_load::{ago, FORMAT, NAME_CHARS, QUICK_SAVE, TUTORIAL_FORMAT, UNREADABLE};
use crate::ui::{
    play_menu::{
        frame::{action_button, button, notice, title},
        GOLD, LINE, MUTED, PALE, TEXT,
    },
    theme::{self, palette},
    top_bar::clock_label,
};
use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Stroke, StrokeKind, TextureId, Ui,
};

const HEADER: f32 = 98.;
const FOOTER: f32 = 76.;
const FIELD: f32 = 60.;
const WARNING: Color32 = Color32::from_rgb(249, 167, 146);

impl SavesMenu {
    pub(super) fn draw(
        &mut self,
        ctx: &egui::Context,
        mode: SavesMode,
        report: &mut SaveReport,
        texture: Option<TextureId>,
        mut portrait: impl FnMut(&SaveHeader) -> Option<TextureId>,
    ) -> Option<Action> {
        let view = ctx.content_rect();
        let room = (view.size() - vec2(24., 30.)).max(vec2(1., 1.));
        let s = (room.y / 660.)
            .clamp(0.88, 1.)
            .min(room.x / 390.)
            .min(room.y / 410.);
        let width = (room.x / s).min(930.);
        let compact = width < 855.;
        let (row, visible) = if compact { (114., 4.) } else { (88., 5.) };
        let save = mode == SavesMode::Save;
        let field = if save { FIELD } else { 0. };
        let web = if cfg!(target_arch = "wasm32") {
            32.
        } else {
            0.
        };
        let rows = (self.listed.len() as f32 * row).clamp(174., visible * row);
        let height = HEADER + field + rows + web + FOOTER + 24.;
        let frame = Rect::from_center_size(view.center(), vec2(width * s, room.y.min(height * s)));
        let id = egui::Id::new("saves_menu");
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id)
                    .anchor(Align2::LEFT_TOP, egui::Vec2::ZERO)
                    .constrain(false)
                    .fade_in(false),
            )
            .frame(egui::Frame::NONE)
            .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 120))
            .show(ctx, |ui| {
                ui.set_min_size(view.size());
                let label = if save { "Save Game" } else { "Load Game" };
                theme::crown_window(ui, frame, s, texture, label);
                let mut body = frame.shrink2(vec2(3., 0.) * s);
                body.min.y += HEADER * s;
                body.max.y -= FOOTER * s;
                let rule = Stroke::new(1., LINE);
                for y in [body.top(), body.bottom()] {
                    ui.painter().hline(body.x_range(), y, rule);
                }
                let padding = if compact { 13. } else { 23. };
                body = body.shrink2(vec2(padding, 12.) * s);
                let foot = Rect::from_center_size(
                    pos2(frame.center().x, frame.bottom() - FOOTER * 0.5 * s),
                    vec2(body.width(), 44. * s),
                );
                let entered = save && self.name_field(ui, body, s);
                body.min.y += field * s;
                if web > 0. {
                    let note = Rect::from_center_size(
                        body.center_bottom() - vec2(0., web * 0.4 * s),
                        vec2(body.width(), web * s),
                    );
                    notice(
                        ui,
                        note,
                        "Saved matches are kept by this browser, for this site.",
                        14. * s,
                    );
                    body.max.y -= web * s;
                }
                if let Some(question) = &self.asking {
                    let (what, key) = match question {
                        Asking::Replace(key) => ("Replace", key),
                        Asking::Delete(key) => ("Delete", key),
                    };
                    if let Some(save) = self.chosen().filter(|save| save.key == *key) {
                        let question =
                            format!("{what} “{}”? This cannot be undone.", save.header.name);
                        message(ui, &mut body, &question, s);
                    } else {
                        self.asking = None;
                    }
                } else if let Some(reason) = self.problem.clone().or_else(|| {
                    let version = self.chosen().map_or("", |save| &save.header.version);
                    Some(report.load_failed.as_ref()?.message(version))
                }) {
                    message(ui, &mut body, &reason, s);
                }
                if self.listed.is_empty() {
                    if body.height() > 90. * s {
                        theme::paint_compass_rose(
                            ui.painter(),
                            body.center() - vec2(0., 18.) * s,
                            21. * s,
                            0.,
                        );
                        body.min.y += 56. * s;
                    }
                    notice(ui, body, "No saved matches yet.", 18. * s);
                } else {
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().id_salt(label).max_rect(body));
                    child.set_clip_rect(body);
                    child.spacing_mut().item_spacing.y = 0.;
                    child.spacing_mut().scroll.dormant_handle_opacity = 0.76;
                    let mut scroll = egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .min_scrolled_height(0.);
                    if self.scroll_to_top {
                        scroll = scroll.vertical_scroll_offset(0.);
                        self.scroll_to_top = false;
                    }
                    let chosen = self.chosen().map(|slot| &slot.key);
                    let quick = key_of(QUICK_SAVE);
                    let picked = scroll
                        .show(&mut child, |ui| {
                            let mut clicked = None;
                            for slot in &self.listed {
                                let size = vec2(ui.available_width(), row * s);
                                let (rect, hit) = ui.allocate_exact_size(size, Sense::click());
                                if hit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Tab)) {
                                    hit.scroll_to_me(None);
                                }
                                if !ui.is_rect_visible(rect) {
                                    continue;
                                }
                                let selected = chosen == Some(&slot.key);
                                let hit = Slot {
                                    header: &slot.header,
                                    portrait: portrait(&slot.header),
                                    quick: quick == slot.key,
                                    selected,
                                    now: self.now,
                                }
                                .show(ui, rect, hit, s, compact);
                                if hit.clicked() {
                                    clicked = Some((slot, hit.double_clicked()));
                                }
                            }
                            clicked
                        })
                        .inner;
                    if let Some((slot, double)) = picked {
                        self.asking = None;
                        report.load_failed = None;
                        if save {
                            self.name.clone_from(&slot.header.name);
                            self.problem = None;
                        } else {
                            self.picked = Some(slot.key.clone());
                            if double {
                                return Some(Action::Load(slot.key.clone()));
                            }
                        }
                    }
                }
                self.actions(ui, foot, mode, texture, entered)
            })
            .inner
    }

    fn name_field(&mut self, ui: &mut Ui, body: Rect, s: f32) -> bool {
        let mut edit =
            Rect::from_min_size(body.min + vec2(0., 3.) * s, vec2(body.width(), 40. * s));
        title(ui, edit, "Name", 17. * s, GOLD, false);
        edit.min.x += 76. * s;
        let response = ui.place(
            edit,
            egui::TextEdit::singleline(&mut self.name)
                .id(ui.id().with("save_name"))
                .char_limit(NAME_CHARS)
                .margin(egui::Margin::symmetric(10, 3))
                .font(FontId::proportional(18. * s))
                .vertical_align(egui::Align::Center)
                .desired_width(f32::INFINITY),
        );
        if self.focus_name {
            response.request_focus();
            self.focus_name = false;
        }
        if response.changed() {
            self.asking = None;
            self.problem = None;
        }
        response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
    }

    fn actions(
        &mut self,
        ui: &Ui,
        foot: Rect,
        mode: SavesMode,
        texture: Option<TextureId>,
        entered: bool,
    ) -> Option<Action> {
        let width = (foot.width() * 0.31).min(foot.height() * 4.);
        let cell = |x| Rect::from_center_size(pos2(x, foot.center().y), vec2(width, foot.height()));
        let left = cell(foot.left() + width / 2.);
        let right = cell(foot.right() - width / 2.);
        // Confirm on the left, away from both Delete and Save. A repeated
        // click can never accept a question the player hasn't read yet.
        if let Some(question) = &self.asking {
            let replacing = matches!(question, Asking::Replace(_));
            let no = if replacing { "Cancel" } else { "Keep" };
            if action_button(ui, right, no, texture, false, true) {
                self.asking = None;
            } else if confirm(ui, left, replacing) {
                return match self.asking.take()? {
                    Asking::Delete(key) => Some(Action::Delete(key)),
                    Asking::Replace(_) => Some(Action::Save(clean_name(&self.name))),
                };
            }
            return None;
        }
        let selected = self.chosen();
        if action_button(ui, left, "Back", texture, false, true) {
            return Some(Action::Back);
        }
        if action_button(
            ui,
            cell(foot.center().x),
            "Delete",
            texture,
            false,
            selected.is_some(),
        ) {
            self.asking = selected.map(|save| Asking::Delete(save.key.clone()));
        } else if mode == SavesMode::Load {
            if action_button(ui, right, "Load", texture, true, selected.is_some()) {
                return selected.map(|save| Action::Load(save.key.clone()));
            }
        } else if action_button(
            ui,
            right,
            "Save",
            texture,
            true,
            !clean_name(&self.name).is_empty(),
        ) || entered
        {
            return self.request_save();
        }
        None
    }
}

fn confirm(ui: &Ui, rect: Rect, replacing: bool) -> bool {
    // A distinct id keeps keyboard focus off the destructive action
    // when Delete was pressed with Enter.
    let (label, id) = if replacing {
        ("Replace", "Confirm replacement")
    } else {
        ("Delete", "Confirm deletion")
    };
    let hit = button(ui, rect, id);
    let strength = if hit.hovered() || hit.has_focus() {
        0.3
    } else {
        0.14
    };
    ui.painter().rect(
        rect,
        3.,
        palette::DANGER.gamma_multiply(strength),
        Stroke::new(1., palette::DANGER),
        StrokeKind::Inside,
    );
    title(ui, rect, label, rect.height() * 0.42, WARNING, true);
    hit.clicked()
}

/// Fit the whole question, including long save names. System errors may
/// be arbitrarily long, so scroll those separately from the matches.
fn message(ui: &mut Ui, body: &mut Rect, text: &str, s: f32) {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(16. * s),
        WARNING,
        body.width() - 16. * s,
    );
    job.halign = egui::Align::Center;
    let g = ui.painter().layout_job(job);
    let h = g.size().y.min(body.height() * 0.62);
    let area = Rect::from_min_max(body.left_bottom() - vec2(0., h), body.max);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("saves_message")
            .max_rect(area),
    );
    child.set_clip_rect(area);
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.)
        .auto_shrink(false)
        .show(&mut child, |ui| {
            ui.set_min_height(g.size().y);
            ui.painter().galley(ui.cursor().center_top(), g, WARNING);
        });
    body.max.y = area.top() - 10. * s;
}

struct Slot<'a> {
    header: &'a SaveHeader,
    portrait: Option<TextureId>,
    quick: bool,
    selected: bool,
    now: u64,
}

impl Slot<'_> {
    fn show(
        &self,
        ui: &Ui,
        rect: Rect,
        hit: egui::Response,
        s: f32,
        compact: bool,
    ) -> egui::Response {
        let p = ui.painter_at(rect);
        let hot = hit.hovered() || hit.has_focus();
        let card = rect.shrink2(vec2(4., 3.) * s);
        let (fill, border) = if self.selected {
            (palette::CARD_SELECTED, if hot { PALE } else { GOLD })
        } else if hot {
            (palette::BUTTON_HOVER, GOLD)
        } else {
            (Color32::from_black_alpha(52), LINE)
        };
        p.rect(card, 3., fill, Stroke::new(1., border), StrokeKind::Inside);
        let center = card.left_center() + vec2(42., 0.) * s;
        theme::paint_medallion(&p, center, 24. * s, self.portrait, self.selected || hot);

        let h = self.header;
        let when = ago(h.saved_at, self.now);
        let who = h.who();
        // Of a header it can't read, the game knows no map and no opponents.
        let (world, progress) = if h.format != UNREADABLE {
            (h.setting(), h.progress())
        } else if h.version.is_empty() {
            ("Not readable here".to_owned(), String::new())
        } else {
            let version = format!("Saved in version {}", h.version);
            ("Not readable here".to_owned(), version)
        };
        let name = if self.selected { PALE } else { TEXT };
        let first = card.left() + 85. * s;
        let end = card.right() - 16. * s;
        let date = end - 121. * s;
        let y = card.center().y;
        let line = |x: f32,
                    dy: f32,
                    right: f32,
                    words: &str,
                    pt: f32,
                    color: Color32,
                    align_right: bool| {
            let g =
                theme::wrapped_galley(ui, words, FontId::proportional(pt * s), color, right - x, 1);
            let left = if align_right { right - g.size().x } else { x };
            p.galley(pos2(left, y + dy * s - g.size().y * 0.5), g, color);
        };
        let special = if h.format == TUTORIAL_FORMAT {
            Some(("Tutorial", palette::BONUS))
        } else if h.format != FORMAT {
            Some(("Incompatible", WARNING))
        } else if self.quick {
            // The file doesn't record whether Quick Save or the automatic
            // timer wrote this slot most recently. Either can replace it.
            Some(("Autosave slot", palette::BONUS))
        } else {
            None
        };
        let top = if compact { -33. } else { -13. };
        let bottom = top + 25.;
        line(date, top, end, &when, 15., MUTED, true);
        if let Some((label, ink)) = special {
            line(date, bottom, end, label, 15., ink, true);
        }
        if compact {
            let last = if special.is_some() { date } else { end };
            line(first, top, date, &h.name, 19., name, false);
            line(first, bottom, last, &who, 15., MUTED, false);
            line(first, 13., end, &world, 15., TEXT, false);
            line(first, 34., end, &progress, 15., MUTED, false);
        } else {
            let split = date - 272. * s;
            line(first, top, split - 14. * s, &h.name, 20., name, false);
            line(first, bottom, split - 14. * s, &who, 15.5, MUTED, false);
            line(split, top, date, &world, 16., TEXT, false);
            line(split, bottom, date, &progress, 15.5, MUTED, false);
        }

        let mut details = format!(
            "{}\n{who}\n{world}\n{progress} · {}\nSaved {when}",
            h.name,
            clock_label(h.played_seconds)
        );
        if !h.version.is_empty() {
            details.push_str(&format!(" · Version {}", h.version));
        }
        if self.quick {
            details.push_str("\nQuick Save and autosave both replace this match.");
        }
        hit.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &details));
        hit.on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(details)
    }
}
