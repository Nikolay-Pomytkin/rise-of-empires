//! Full-width command bar along the bottom of the screen.
//!
//! The bar holds three sections: build commands on the left, the minimap in a
//! raised crest at the centre, and the selection on the right. This module
//! paints the bar and its two inset wells. The sections draw their own
//! contents into the wells (`building_panel`, `minimap`, `selection`).

use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, Mesh, Painter, Rect, Shape, Stroke};

use super::minimap::MINIMAP_OUTER_RADIUS;
use super::theme::{self, palette};

/// Height of the bar, in logical pixels. The minimap crest rises above it.
pub const BAR_HEIGHT: f32 = 160.0;
/// Gap between the screen edge, the wells, and the minimap crest.
const PAD: f32 = 12.0;
const WELL_TOP: f32 = 16.0;
const WELL_BOTTOM: f32 = 10.0;
const LEFT_WELL_WIDTH: f32 = 430.0;
const RIGHT_WELL_WIDTH: f32 = 360.0;

pub(super) const BAR_TOP_COLOR: Color32 = Color32::from_rgb(22, 36, 50);
const BAR_BOTTOM_COLOR: Color32 = Color32::from_rgb(8, 14, 21);
const WELL_FILL: Color32 = Color32::from_rgba_premultiplied(4, 8, 12, 215);

/// The bar's rectangle on screen.
pub fn bar_rect(ctx: &egui::Context) -> Rect {
    let screen = ctx.screen_rect();
    Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - BAR_HEIGHT),
        screen.max,
    )
}

/// Inset panel for the build commands. Narrows on small windows so it never
/// runs under the minimap.
pub fn left_well(ctx: &egui::Context) -> Rect {
    let bar = bar_rect(ctx);
    let room = bar.center().x - MINIMAP_OUTER_RADIUS - PAD - (bar.left() + PAD);
    Rect::from_min_size(
        pos2(bar.left() + PAD, bar.top() + WELL_TOP),
        vec2(
            LEFT_WELL_WIDTH.min(room).max(0.0),
            BAR_HEIGHT - WELL_TOP - WELL_BOTTOM,
        ),
    )
}

/// Inset panel for the selection.
pub fn right_well(ctx: &egui::Context) -> Rect {
    let bar = bar_rect(ctx);
    let room = bar.right() - PAD - (bar.center().x + MINIMAP_OUTER_RADIUS + PAD);
    let width = RIGHT_WELL_WIDTH.min(room).max(0.0);
    Rect::from_min_size(
        pos2(bar.right() - PAD - width, bar.top() + WELL_TOP),
        vec2(width, BAR_HEIGHT - WELL_TOP - WELL_BOTTOM),
    )
}

pub fn ui_hud_bar(mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let left = left_well(ctx);
    let right = right_well(ctx);
    egui::TopBottomPanel::bottom("hud_bar")
        .exact_height(BAR_HEIGHT)
        .resizable(false)
        .show_separator_line(false)
        .frame(egui::Frame::NONE)
        .show(ctx, |ui| {
            let rect = ui.max_rect();
            let painter = ui.painter();
            paint_bar(painter, rect);
            for well in [left, right] {
                paint_well(painter, well);
            }
            // Claim the area so clicks on the bar never reach the map.
            ui.allocate_rect(rect, egui::Sense::click());
        });
}

fn paint_bar(painter: &Painter, rect: Rect) {
    // Vertical wash: lighter ink at the top edge, deep ink at the bottom.
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_bottom(), BAR_BOTTOM_COLOR);
    mesh.colored_vertex(rect.left_bottom(), BAR_BOTTOM_COLOR);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));

    // Gilded top edge: a bright rule over a dim one, like a map's border.
    let top = rect.top();
    painter.add(Shape::line_segment(
        [pos2(rect.left(), top + 0.5), pos2(rect.right(), top + 0.5)],
        Stroke::new(1.5, palette::GOLD),
    ));
    painter.add(Shape::line_segment(
        [pos2(rect.left(), top + 5.0), pos2(rect.right(), top + 5.0)],
        Stroke::new(1.0, palette::GOLD_DIM),
    ));
    // Studs along the rule.
    let mut x = rect.left() + 40.0;
    while x < rect.right() - 20.0 {
        theme::paint_diamond(painter, pos2(x, top + 2.75), 2.5, palette::GOLD_DIM);
        x += 80.0;
    }
}

fn paint_well(painter: &Painter, well: Rect) {
    if well.width() < 40.0 {
        return;
    }
    painter.rect(
        well,
        2.0,
        WELL_FILL,
        Stroke::new(1.0, palette::GOLD_DIM),
        egui::StrokeKind::Inside,
    );
    theme::paint_hud_ornaments(painter, well);
}
