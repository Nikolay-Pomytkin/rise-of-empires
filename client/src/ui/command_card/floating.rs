//! The three common command layouts. The other cards use the same panel
//! and can scroll when their tables or instructions need extra room.

use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, Ui,
};
use shared::{BuildingCategory, EntityId, PRODUCTION_QUEUE_SIZE};

use super::{icon_tooltip, paint_cell, palette, Card, Tile, TileClick};

pub(super) fn show_card(
    ctx: &egui::Context,
    well: Rect,
    mode: crate::settings::HudLayout,
    card: &Card,
    selected: Option<EntityId>,
    contents: impl FnOnce(&mut Ui, f32),
) {
    super::super::hud_bar::show_panel(ctx, "command_card", well, mode, |ui, _| {
        // Some research tables have more columns than fit in a small
        // window. Keep the player able to reach every tile and note.
        egui::ScrollArea::both()
            .id_salt((std::mem::discriminant(card), selected))
            .auto_shrink(false)
            .min_scrolled_width(0.)
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                // Even at the smallest window size the order labels and
                // all ten queue slots need room to remain legible.
                ui.set_min_size(vec2(160., 88.));
                let width = ui.available_width();
                contents(ui, width);
            });
    });
}

/// All three buttons get the same width. Reserve the gutters between
/// them for the panel background, including while a button is hovered.
fn row_button(row: Rect, count: usize, index: usize) -> Rect {
    let gap = (row.width() * 0.022).min(8.);
    let step = (row.width() + gap) / count as f32;
    Rect::from_min_size(
        row.min + vec2(step * index as f32, 0.),
        vec2(step - gap, row.height()),
    )
}

pub(super) fn categories(ui: &mut Ui, tiles: &[(BuildingCategory, Tile)]) -> Option<usize> {
    let (row, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let mut picked = None;
    for (index, (_, tile)) in tiles.iter().enumerate() {
        let button = row_button(row, tiles.len(), index);
        let height = button.height().min(button.width() * 1.3);
        let rect = Rect::from_center_size(button.center(), vec2(button.width(), height));
        let response = ui.interact(rect, ui.id().with(("category", index)), Sense::click());
        paint_cell(ui, rect, tile, response.hovered());
        if response.clicked() {
            picked = Some(index);
        }
        response
            .on_hover_ui(|ui| icon_tooltip(ui, tile))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    picked
}

/// Fit the caption on a single line even when the user shrinks the panel.
pub(super) fn label(painter: &Painter, rect: Rect, text: &str, size: f32, ink: Color32) {
    let mut font = size;
    let galley = loop {
        let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(font), ink);
        if g.size().x <= rect.width() - 4. || font <= 8. {
            break g;
        }
        font -= 0.5;
    };
    painter
        .with_clip_rect(rect)
        .galley(rect.center() - galley.size() * 0.5, galley, ink);
}

pub(super) fn army(
    ui: &mut Ui,
    orders: &[Tile; 3],
    stances: &[Tile; 3],
) -> (Option<usize>, Option<usize>) {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let gap = 7.;
    let height = (rect.height() - gap) * 0.65;
    let mut picked = [None, None];
    for (row, tiles) in [orders, stances].into_iter().enumerate() {
        let band = if row == 0 {
            rect.with_max_y(rect.top() + height)
        } else {
            rect.with_min_y(rect.top() + height + gap)
        };
        for (index, tile) in tiles.iter().enumerate() {
            let button = row_button(band, tiles.len(), index);
            let response = ui.interact(button, ui.id().with(("army", row, index)), Sense::click());
            let painter = ui.painter();
            let (fill, edge, ink) = if tile.selected {
                (palette::CARD_SELECTED, palette::GOLD, palette::GOLD_BRIGHT)
            } else if response.hovered() {
                (palette::BUTTON_HOVER, palette::GOLD, palette::PARCHMENT)
            } else if row == 0 {
                (
                    Color32::from_rgb(26, 50, 70),
                    Color32::from_rgb(93, 114, 130),
                    palette::PARCHMENT,
                )
            } else {
                (
                    palette::PLAQUE,
                    Color32::from_rgb(60, 79, 95),
                    palette::PARCHMENT,
                )
            };
            painter.rect(
                button,
                4.,
                fill,
                Stroke::new(1., edge),
                egui::StrokeKind::Inside,
            );
            if let Some(key) = tile.hotkey {
                let cap =
                    Rect::from_center_size(button.right_top() + vec2(-12., 12.), vec2(17., 17.));
                painter.rect_filled(cap, 2., palette::INK_DEEP);
                painter.text(
                    cap.center(),
                    Align2::CENTER_CENTER,
                    key,
                    FontId::monospace(11.),
                    palette::GOLD_BRIGHT,
                );
                let offset = ((80. - button.width()) * 0.2).max(0.);
                let center = button.center_top() + vec2(-offset, button.height() * 0.33);
                let radius = (button.width() * 0.16).min(button.height() * 0.18).min(12.);
                order_mark(painter, center, radius, index);
                let text = if tile.selected {
                    &tile.subtitle
                } else {
                    &tile.title
                };
                label(
                    painter,
                    button.with_min_y(button.top() + button.height() * 0.53),
                    text,
                    15.,
                    ink,
                );
            } else {
                label(painter, button, &tile.title, 14., ink);
            }
            if response.clicked() {
                picked[row] = Some(index);
            }
            response
                .on_hover_ui(|ui| icon_tooltip(ui, tile))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    (picked[0], picked[1])
}

fn order_mark(painter: &Painter, center: egui::Pos2, radius: f32, index: usize) {
    let pen = Stroke::new(1.7, palette::GOLD_BRIGHT);
    let at = |x, y| center + vec2(x, y) * radius;
    match index {
        0 => {
            for size in [0.4, 0.82] {
                painter.circle_stroke(at(-0.16, 0.16), size * radius, pen);
            }
            painter.arrow(at(-0.16, 0.16), vec2(1.25, -1.25) * radius, pen);
        }
        1 => {
            for sign in [-1., 1.] {
                painter.arrow(at(-sign, -sign * 0.4), vec2(2. * sign, 0.) * radius, pen);
            }
        }
        _ => {
            painter.circle_stroke(center, radius, pen);
            painter.rect_filled(
                Rect::from_center_size(center, vec2(radius * 0.8, radius * 0.8)),
                1.,
                palette::GOLD_BRIGHT,
            );
        }
    }
}

/// The town's sole trainable unit and its live queue. Right-click remains
/// available on a full or unaffordable queue, as for other production tiles.
pub(super) fn training(ui: &mut Ui, tile: &Tile) -> Option<TileClick> {
    let width = ui.available_width();
    let side = (ui.available_height() - 36.)
        .clamp(60., 110.)
        .min(width * 0.33);
    let (rect, _) = ui.allocate_exact_size(vec2(width, side.max(56.)), Sense::hover());
    let art = Rect::from_center_size(rect.left_center() + vec2(side * 0.5, 0.), vec2(side, side));
    let response = ui.interact(art, ui.id().with("recruit"), Sense::click());
    paint_cell(ui, art, tile, response.hovered());
    let painter = ui.painter();
    if tile.enabled {
        let radius = (side * 0.14).min(12.);
        let center = art.right_bottom() - vec2(radius, radius);
        painter.circle(
            center,
            radius,
            palette::PLAQUE,
            Stroke::new(1.5, palette::GOLD),
        );
        let pen = Stroke::new(1.75, palette::GOLD_BRIGHT);
        for delta in [vec2(radius * 0.5, 0.), vec2(0., radius * 0.5)] {
            painter.line_segment([center - delta, center + delta], pen);
        }
    }
    let info = rect.with_min_x(art.right() + width * 0.05);
    let queue = ui.interact(info, ui.id().with("queue"), Sense::click());
    let font = (info.width() * 0.09).clamp(10., 17.);
    let count = tile.badge.unwrap_or_default();
    let progress = tile.progress.unwrap_or(0.).clamp(0., 1.);
    painter.text(
        info.left_top(),
        Align2::LEFT_TOP,
        &tile.title,
        FontId::proportional(font),
        palette::PARCHMENT,
    );
    painter.text(
        info.right_top(),
        Align2::RIGHT_TOP,
        if count == 0 {
            "Idle".to_owned()
        } else {
            format!("{:.0}%", progress * 100.)
        },
        FontId::proportional(font),
        palette::GOLD_BRIGHT,
    );
    let track = Rect::from_center_size(info.center(), vec2(info.width(), 8.));
    painter.rect_filled(track, 2., palette::INK_DEEP);
    painter.rect_filled(
        track.with_max_x(track.left() + progress * track.width()),
        2.,
        palette::GOLD,
    );
    let number = painter.text(
        info.right_bottom(),
        Align2::RIGHT_BOTTOM,
        format!("{count} / {PRODUCTION_QUEUE_SIZE}"),
        FontId::proportional(font.min(15.)),
        palette::PARCHMENT,
    );
    let step = (number.left() - info.left() - 6.) / PRODUCTION_QUEUE_SIZE as f32;
    for i in 0..PRODUCTION_QUEUE_SIZE {
        let p = pos2(
            info.left() + step * i as f32,
            info.bottom() - number.height(),
        );
        let slot = Rect::from_min_size(p, vec2(step * 0.83, number.height()));
        let fill = if i < count {
            palette::GOLD
        } else {
            palette::INK_DEEP
        };
        painter.rect(
            slot,
            1.,
            fill,
            Stroke::new(1., palette::GOLD_DIM),
            egui::StrokeKind::Inside,
        );
    }
    let click = if response.clicked() && tile.enabled {
        Some(TileClick::Primary(0))
    } else if response.secondary_clicked() || queue.secondary_clicked() {
        Some(TileClick::Secondary(0))
    } else {
        None
    };
    let response = response.on_hover_ui(|ui| icon_tooltip(ui, tile));
    queue.on_hover_ui(|ui| icon_tooltip(ui, tile));
    if tile.enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    click
}
