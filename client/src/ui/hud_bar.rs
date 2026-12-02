//! The three panels along the bottom of the screen: commands at the bottom
//! left, the minimap in its crest at the bottom centre, and the selection at
//! the bottom right, with the map showing in between.
//!
//! This module lays the panels out and paints the two side panels; the
//! sections draw their own contents into them (`command_card`, `minimap`,
//! `selection`). Each panel's size is a setting ([`Settings`]).

use bevy::prelude::Res;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, Mesh, Painter, Rect, Shape, Stroke};

use super::minimap::minimap_outer_radius;
use super::theme::{self, palette};
use crate::settings::Settings;

/// Size of the command panel at its normal size, in logical pixels.
const LEFT_SIZE: egui::Vec2 = vec2(560.0, 186.0);
/// Size of the selection panel at its normal size.
const RIGHT_SIZE: egui::Vec2 = vec2(460.0, 186.0);
/// Gap between a panel and the screen's edges.
const MARGIN: f32 = 10.0;
/// Gap kept between a side panel and the minimap crest.
const GAP: f32 = 14.0;

pub(super) const BAR_TOP_COLOR: Color32 = Color32::from_rgb(22, 36, 50);
const BAR_BOTTOM_COLOR: Color32 = Color32::from_rgb(8, 14, 21);

/// How much of the bottom of the screen the panels cover at most, in
/// logical pixels (the camera lets the map's edge scroll clear of it).
pub fn hud_height(settings: &Settings) -> f32 {
    (LEFT_SIZE.y * settings.command_panel_size).max(RIGHT_SIZE.y * settings.selection_panel_size)
        + MARGIN
}

/// The command panel, at the bottom left. Narrows on small windows so it
/// never runs under the minimap.
pub fn left_well(ctx: &egui::Context, settings: &Settings) -> Rect {
    let screen = ctx.screen_rect();
    let size = LEFT_SIZE * settings.command_panel_size;
    let room = screen.center().x - minimap_outer_radius() - GAP - (screen.left() + MARGIN);
    Rect::from_min_size(
        pos2(screen.left() + MARGIN, screen.bottom() - MARGIN - size.y),
        vec2(size.x.min(room).max(0.0), size.y),
    )
}

/// The selection panel, at the bottom right.
pub fn right_well(ctx: &egui::Context, settings: &Settings) -> Rect {
    let screen = ctx.screen_rect();
    let size = RIGHT_SIZE * settings.selection_panel_size;
    let room = screen.right() - MARGIN - (screen.center().x + minimap_outer_radius() + GAP);
    let width = size.x.min(room).max(0.0);
    Rect::from_min_size(
        pos2(
            screen.right() - MARGIN - width,
            screen.bottom() - MARGIN - size.y,
        ),
        vec2(width, size.y),
    )
}

/// Paint the side panels behind their contents. Each claims its own area,
/// so clicks on it never reach the map; between them the map is live.
pub fn ui_hud_bar(mut contexts: EguiContexts, settings: Res<Settings>) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    for (id, well) in [
        ("hud_left", left_well(ctx, &settings)),
        ("hud_right", right_well(ctx, &settings)),
    ] {
        if well.width() < 40.0 {
            continue;
        }
        egui::Area::new(egui::Id::new(id))
            .fixed_pos(well.min)
            .order(egui::Order::Background)
            .constrain(false)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(well.size(), egui::Sense::click());
                paint_panel(ui.painter(), rect);
            });
    }
}

/// A panel: a vertical wash from lighter ink to deep ink, a gilded double
/// rule round it and ornaments at the corners.
fn paint_panel(painter: &Painter, rect: Rect) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_bottom(), BAR_BOTTOM_COLOR);
    mesh.colored_vertex(rect.left_bottom(), BAR_BOTTOM_COLOR);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.5, palette::GOLD),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(4.5),
        1.0,
        Stroke::new(1.0, palette::GOLD_DIM),
        egui::StrokeKind::Inside,
    );
    theme::paint_hud_ornaments(painter, rect.shrink(4.0));
}
