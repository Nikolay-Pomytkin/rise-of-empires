//! The Crown chart table. Keep the map interactive while inspecting an
//! army, reading a dispatch or deciding how to meet an invasion.

mod cards;
mod recap;
mod setup;
mod table;

use super::*;
use crate::ui::theme::{self, palette::*};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, StrokeKind, TextureId, Ui};
use sim::conquest::{
    battle_ages, reward, Instant, Neutral, Route, Target, FORTIFY_COST, RECRUIT_COST, TURNS_PER_AGE,
};

const MUTED: Color32 = Color32::from_rgb(189, 202, 211);

/// The same header and footer proportions as Play Game. Only the body scrolls.
pub(super) struct Window {
    head: Rect,
    pub(super) body: Rect,
    foot: Rect,
    scale: f32,
}

impl Window {
    fn paint(
        ui: &Ui,
        screen: Rect,
        size: egui::Vec2,
        sheet: Option<TextureId>,
        title: &str,
    ) -> Self {
        let room = screen.size().max(vec2(1., 1.));
        let scale = (room.y / size.y)
            .clamp(0.8, 1.)
            .min(room.x / 500.)
            .min(room.y / 330.);
        let r = Rect::from_center_size(screen.center(), room.min(size));
        theme::crown_window(ui, r, scale, sheet, title);
        let area = r.shrink(2. * scale);
        let head = Rect::from_min_size(area.min, vec2(area.width(), 96. * scale));
        let foot = Rect::from_min_max(area.left_bottom() - vec2(0., 76. * scale), area.max);
        let body = Rect::from_min_max(head.left_bottom(), foot.right_top());
        for y in [body.top(), body.bottom()] {
            ui.painter()
                .hline(body.x_range(), y, (1., GOLD.gamma_multiply(0.35)));
        }
        Self {
            head,
            body,
            foot,
            scale,
        }
    }
    pub(super) fn actions(&self, width: f32) -> [Rect; 3] {
        let end = self.foot.shrink2(vec2(22., 15.) * self.scale);
        let w = (width * self.scale).min(end.width() * 0.46);
        let left = Rect::from_min_size(end.min, vec2(w, end.height()));
        let right = left.translate(vec2(end.width() - w, 0.));
        let center =
            Rect::from_min_max(left.right_top(), right.left_bottom()).shrink2(vec2(8., 0.));
        [left, center, right]
    }
}

/// Keep the edges of the world clickable only after closing a dialog.
pub(super) fn dialog<T>(
    ctx: &egui::Context,
    id: &str,
    title: &str,
    size: egui::Vec2,
    sheet: Option<TextureId>,
    draw: impl FnOnce(&mut Ui, Window) -> T,
) -> egui::ModalResponse<T> {
    let view = ctx.viewport_rect();
    let size = size.min((view.size() - vec2(28., 32.)).max(vec2(1., 1.)));
    egui::Modal::new(egui::Id::new(id))
        .frame(egui::Frame::NONE)
        .backdrop_color(Color32::from_rgba_unmultiplied(4, 12, 22, 145))
        .show(ctx, |ui| {
            ui.set_min_size(size);
            let rect = Rect::from_min_size(ui.min_rect().min, size);
            let window = Window::paint(ui, rect, size, sheet, title);
            draw(ui, window)
        })
}

pub(super) fn button(ui: &mut Ui, text: &str, primary: bool, enabled: bool) -> Response {
    let size = vec2(ui.available_width(), if primary { 36. } else { 31. });
    let (r, response) = ui.allocate_exact_size(
        size,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let hot = enabled && (response.hovered() || response.has_focus());
    let p = ui.painter();
    let ink = if primary && enabled {
        theme::crown_primary(p, r, None, hot)
    } else {
        p.rect(
            r,
            3,
            if hot {
                GOLD.gamma_multiply(0.13)
            } else {
                BUTTON
            },
            (1., GOLD.gamma_multiply(if enabled { 0.6 } else { 0.25 })),
            StrokeKind::Inside,
        );
        if hot {
            GOLD_BRIGHT
        } else if enabled {
            PARCHMENT
        } else {
            PARCHMENT_DIM
        }
    };
    let font = if r.width() < 125. {
        13.
    } else if primary {
        16.
    } else {
        14.
    };
    let g = theme::display_galley_within(ui, text, font, 0.32, ink, r.width() - 7.);
    let truncated = g.elided;
    p.galley(r.center() - g.size() * 0.5, g, ink);
    let response = if truncated {
        response.on_hover_text(text)
    } else {
        response
    };
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

pub(super) fn heading(ui: &mut Ui, text: &str, size: f32) {
    let g = theme::display_galley_within(ui, text, size, 0.7, GOLD_BRIGHT, ui.available_width());
    let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
    ui.painter().galley(r.min, g, GOLD_BRIGHT);
}

pub(super) fn note(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(egui::RichText::new(text.into()).size(14.).color(color)).wrap());
}

fn rule(ui: &mut Ui) {
    ui.add_space(5.);
    theme::paint_divider(ui, ui.available_width());
    ui.add_space(5.);
}

pub(super) fn child(ui: &mut Ui, id: &str, rect: Rect) -> Ui {
    let mut c = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(rect));
    c.shrink_clip_rect(rect);
    c.spacing_mut().item_spacing = vec2(6., 5.);
    c
}

fn row(ui: &mut Ui, labels: &[(&str, Order)], order: &mut Option<Order>) {
    ui.columns(labels.len(), |cols| {
        for (column, (label, request)) in cols.iter_mut().zip(labels) {
            if button(column, label, false, true).clicked() {
                *order = Some(request.clone());
            }
        }
    });
}

pub(super) fn show(
    ctx: &egui::Context,
    world: Option<&mut World>,
    data: &EmpireData,
    art: &crown::Art,
    error: Option<&str>,
    modal: bool,
) -> Option<Order> {
    let mut back = Order::Menu;
    let screen = ctx.viewport_rect();
    let mut order = None;
    if world
        .as_ref()
        .is_none_or(|w| w.run.is_none() || w.recap.as_ref().is_some_and(|r| !r.map_open))
    {
        ctx.layer_painter(egui::LayerId::background()).rect_filled(
            screen,
            0,
            Color32::from_black_alpha(83),
        );
    } else {
        theme::paint_atlas_backdrop(ctx);
    }
    egui::Area::new("Conquest".into())
        .fixed_pos(screen.min)
        .default_size(screen.size())
        .movable(false)
        .fade_in(false)
        .constrain(false)
        .show(ctx, |ui| {
            ui.set_min_size(screen.size());
            if modal {
                ui.disable();
            }
            let Some(world) = world else {
                note(ui, error.unwrap_or("Preparing the map…"), PARCHMENT);
                if button(ui, "Main Menu", false, true).clicked() {
                    order = Some(Order::Menu);
                }
                return;
            };
            if let Some(run) = &world.run {
                if world.recap.as_ref().is_some_and(|r| !r.map_open) {
                    order = recap::show(ui, screen, world, data, art, error);
                    return;
                }
                if world.playback.is_some() {
                    back = Order::Skip;
                } else if world.cards_open {
                    back = Order::Cards;
                } else if world.journal {
                    back = Order::Journal;
                } else if world.destinations {
                    back = Order::Routes;
                } else if world.recap.is_some() {
                    back = Order::Review;
                } else if let Some(origin) = world
                    .source
                    .as_ref()
                    .filter(|from| **from != world.selected && run.campaign.pending().is_none())
                {
                    back = Order::Select(origin.clone(), Pick::Focus);
                }
                if world.cards_open {
                    ui.disable();
                }
                order = table::show(ui, screen, world, data, art, error);
                if world.cards_open && !modal {
                    order = cards::show(ctx, world, art.frame);
                }
                return;
            }
            order = setup::show(ui, screen, world, data, art, error);
            // This branch also runs behind the save dialog and during
            // egui's invisible sizing passes. Only the front screen counts.
            world.discovery.setup_drawn =
                !modal && ui.is_rect_visible(screen) && !ctx.will_discard();
        });
    if !modal && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        return Some(back);
    }
    order
}

pub(crate) fn mission(
    ctx: &egui::Context,
    battle: &Encounter,
    tick: u64,
    rate: u32,
    top: f32,
) -> f32 {
    let message = match battle.hold_ticks_left(tick, rate) {
        Some(0) => "Retake and secure your capital.".to_owned(),
        Some(ticks) => {
            let seconds = ticks.div_ceil(u64::from(rate.max(1)));
            format!(
                "Hold your capital against two raids    {}:{:02}",
                seconds / 60,
                seconds % 60
            )
        }
        None => battle.objective_text().to_owned(),
    };
    let width = ctx.viewport_rect().width();
    theme::map_label("conquest objective")
        .anchor(Align2::CENTER_TOP, vec2(0., top))
        .show(ctx, |ui| {
            theme::hud_frame().show(ui, |ui| {
                ui.set_max_width((width * 0.48).clamp(190., 430.));
                note(ui, message, GOLD_BRIGHT);
            });
        })
        .response
        .rect
        .height()
}

pub(super) fn result(
    ctx: &egui::Context,
    result: Option<&(Outcome, String)>,
    finished: bool,
    sheet: Option<TextureId>,
    error: Option<&str>,
) -> bool {
    let title = match result {
        Some((Outcome::Victory, _)) => "Victory",
        Some((Outcome::Defeat, _)) => "Defeat",
        Some((Outcome::Draw, _)) => "Draw",
        None => "Battle unresolved",
    };
    let lines = result.map_or(0, |(_, text)| text.lines().count());
    let height = 265. + lines as f32 * 34. + if error.is_some() { 56. } else { 0. };
    dialog(
        ctx,
        "conquest result",
        title,
        vec2(548., height),
        sheet,
        |ui, window| {
            let mut body = child(ui, "summary", window.body.shrink(20.));
            egui::ScrollArea::vertical().show(&mut body, |ui| {
                if let Some((_, text)) = result {
                    for (n, line) in text.lines().enumerate() {
                        if n == 1 {
                            rule(ui);
                        }
                        note(ui, line, if n == 0 { GOLD_BRIGHT } else { PARCHMENT });
                    }
                }
                if let Some(reason) = error {
                    note(ui, reason, DANGER);
                }
            });
            let r = window.foot.shrink2(vec2(26., 15.) * window.scale);
            let label = if finished {
                "Campaign summary"
            } else {
                "Return to campaign"
            };
            crown::action_button(ui, r, label, sheet, true, true)
        },
    )
    .inner
}
