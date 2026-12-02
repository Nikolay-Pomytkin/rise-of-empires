//! The three panels along the bottom of the screen: commands at the bottom
//! left, the minimap in its crest at the bottom centre, and the selection at
//! the bottom right, with the map showing in between.
//!
//! This module lays the panels out and shows the two side panels
//! ([`show_panel`]); the sections draw their own contents into them
//! (`command_card`, `selection`), and the minimap draws its own crest. Each
//! panel's size is a setting ([`Settings`]).

use bevy_egui::egui;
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
/// Space between a side panel's edge and its contents.
pub(super) const WELL_MARGIN: egui::Vec2 = vec2(14.0, 10.0);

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
    let room = screen.center().x
        - minimap_outer_radius(settings.minimap_size)
        - GAP
        - (screen.left() + MARGIN);
    Rect::from_min_size(
        pos2(screen.left() + MARGIN, screen.bottom() - MARGIN - size.y),
        vec2(size.x.min(room).max(0.0), size.y),
    )
}

/// The selection panel, at the bottom right.
pub fn right_well(ctx: &egui::Context, settings: &Settings) -> Rect {
    let screen = ctx.screen_rect();
    let size = RIGHT_SIZE * settings.selection_panel_size;
    let room = screen.right()
        - MARGIN
        - (screen.center().x + minimap_outer_radius(settings.minimap_size) + GAP);
    let width = size.x.min(room).max(0.0);
    Rect::from_min_size(
        pos2(
            screen.right() - MARGIN - width,
            screen.bottom() - MARGIN - size.y,
        ),
        vec2(width, size.y),
    )
}

/// Show a side panel at `well`, with `add_contents` laid out inside its
/// margins. The panel is one area covering the whole well, so all of it is
/// UI to egui: clicks on its empty parts never reach the map, and the
/// camera's edge pan treats it as UI. (Painted on the background layer it
/// would not be: egui counts that layer as the map's.)
pub(super) fn show_panel(
    ctx: &egui::Context,
    id: &str,
    well: Rect,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(well.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(well.size(), egui::Sense::click());
            if rect.width() >= 40.0 {
                paint_panel(ui.painter(), rect);
            }
            let inner = Rect::from_min_max(rect.min + WELL_MARGIN, rect.max - WELL_MARGIN);
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_clip_rect(rect.shrink(1.0));
                ui.set_width(inner.width());
                add_contents(ui, inner.width());
            });
        });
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

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, pointer: egui::Pos2, well: Rect) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            show_panel(ctx, "panel", well, |ui, width| {
                ui.allocate_exact_size(vec2(width, 20.0), egui::Sense::click());
            });
        });
    }

    #[test]
    fn the_whole_panel_is_ui() {
        let ctx = egui::Context::default();
        let well = Rect::from_min_size(pos2(10.0, 704.0), vec2(546.0, 186.0));
        for pointer in [pos2(420.0, 865.0), pos2(30.0, 715.0), pos2(200.0, 720.0)] {
            frame(&ctx, pointer, well);
            frame(&ctx, pointer, well);
            assert!(ctx.is_pointer_over_area(), "{pointer:?}");
        }
        frame(&ctx, pos2(700.0, 400.0), well);
        assert!(!ctx.is_pointer_over_area());
    }
}
