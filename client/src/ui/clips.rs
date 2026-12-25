//! Fewer draws for the same interface.
//!
//! Nearly all of the interface is drawn from one picture, the one with the
//! letters in it, and could go to the graphics chip in one draw. But egui
//! begins another wherever the area that things are clipped to changes, and
//! each number in the top bar is clipped to a cell of its own, though it
//! hardly ever reaches the edge. A late match took some fifty draws for its
//! panels, each of them a few dozen calls to the browser.
//!
//! So whatever its area cuts nothing off is clipped to the whole window
//! instead. That changes no pixel.

use bevy::prelude::Local;
use bevy_egui::{egui, EguiContexts};
use egui::emath::GuiRounding;
use egui::epaint::ClippedShape;
use egui::{Rect, Shape};

/// Lines and filled shapes have their edges smoothed, so they reach this far
/// beyond their bounds at most, in pixels.
const SMOOTHED: f32 = 2.0;

/// A mesh with more corners than this takes longer to measure than a draw:
/// the marks on the minimap.
const LARGE: usize = 1000;

/// Have egui clip to the window from now on.
pub fn install(mut contexts: EguiContexts, mut done: Local<bool>) {
    if *done {
        return;
    }
    if let Ok(ctx) = contexts.ctx_mut() {
        ctx.add_plugin(ClipToWindow);
        *done = true;
    }
}

struct ClipToWindow;

impl egui::Plugin for ClipToWindow {
    fn debug_name(&self) -> &'static str {
        "clip to window"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        let window = ctx.viewport_rect();
        for ClippedShape { clip_rect, shape } in &mut output.shapes {
            if *clip_rect != window && fits(shape, *clip_rect, output.pixels_per_point) {
                *clip_rect = window;
            }
        }
    }
}

/// Whether clipping `shape` to `area` cuts nothing off it.
fn fits(shape: &Shape, area: Rect, pixels_per_point: f32) -> bool {
    let (drawn, beyond) = match shape {
        // It draws itself, and is told the area.
        Shape::Callback(_) => return false,
        Shape::Vec(shapes) => {
            return shapes
                .iter()
                .all(|shape| fits(shape, area, pixels_per_point));
        }
        Shape::Mesh(mesh) if mesh.vertices.len() > LARGE => return false,
        Shape::Mesh(mesh) => (mesh.calc_bounds(), 0.0),
        Shape::Text(text) if text.angle != 0.0 || !text.underline.is_empty() => return false,
        // Letters are drawn as they are, from a whole pixel on.
        Shape::Text(text) => {
            let pos = text.pos.round_to_pixels(pixels_per_point);
            (text.galley.mesh_bounds.translate(pos.to_vec2()), 0.0)
        }
        // The corners of a line stick out, the more the wider it is.
        Shape::Path(path) => (
            shape.visual_bounding_rect(),
            SMOOTHED + path.stroke.width * pixels_per_point,
        ),
        _ => (shape.visual_bounding_rect(), SMOOTHED),
    };
    // The area is cut to whole pixels, and a pixel is drawn if its middle is.
    let area = pixels(area, pixels_per_point).expand(0.5);
    let drawn = (drawn * pixels_per_point).expand(beyond);
    drawn.min.x > area.min.x
        && drawn.min.y > area.min.y
        && drawn.max.x <= area.max.x
        && drawn.max.y <= area.max.y
}

/// The pixels that something clipped to `area` may be drawn on, as
/// `bevy_egui` has it.
fn pixels(area: Rect, pixels_per_point: f32) -> Rect {
    let area = area * pixels_per_point;
    Rect::from_min_max(area.min.round(), area.max.round())
}

#[cfg(test)]
mod tests {
    use super::super::top_bar::{count, CountStyle};
    use super::*;
    use bevy::prelude::{App, Update};
    use bevy_egui::{EguiContext, EguiUserTextures, PrimaryEguiContext};
    use egui::epaint::{Primitive, TextShape};
    use egui::{pos2, vec2, Color32, FontId, Mesh, Stroke};

    const WINDOW: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(900.0, 600.0),
    };

    /// What egui hands on when `paint` has painted.
    fn output(
        shared: bool,
        pixels_per_point: f32,
        mut paint: impl FnMut(&egui::Ui),
    ) -> (egui::Context, Vec<ClippedShape>) {
        let ctx = egui::Context::default();
        if shared {
            ctx.add_plugin(ClipToWindow);
        }
        ctx.set_pixels_per_point(pixels_per_point);
        // An area is laid out unseen first.
        let mut frame = || {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(WINDOW),
                ..Default::default()
            });
            egui::Area::new(egui::Id::new("panel"))
                .fixed_pos(egui::Pos2::ZERO)
                .show(&ctx, |ui| {
                    ui.allocate_exact_size(WINDOW.size(), egui::Sense::hover());
                    paint(ui);
                });
            ctx.end_pass()
        };
        let mut shapes = Vec::new();
        for _ in 0..2 {
            let mut output = frame();
            assert_eq!(output.pixels_per_point, pixels_per_point);
            shapes = std::mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
        }
        (ctx, shapes)
    }

    /// How many draws the interface takes, and of how many triangles.
    fn draws(ctx: &egui::Context, shapes: &[ClippedShape]) -> (usize, usize) {
        let clipped = ctx.tessellate(shapes.to_vec(), 1.0);
        let triangles = clipped.iter().map(|clipped| match &clipped.primitive {
            Primitive::Mesh(mesh) => mesh.indices.len() / 3,
            Primitive::Callback(_) => 0,
        });
        (clipped.len(), triangles.sum())
    }

    #[test]
    fn the_game_clips_to_the_window() {
        let mut app = App::new();
        app.init_resource::<EguiUserTextures>()
            .add_systems(Update, install);
        // Nothing is drawn on yet.
        app.update();
        let panels = app.world_mut().spawn(PrimaryEguiContext).id();
        app.update();
        let mut context = app.world_mut().get_mut::<EguiContext>(panels).unwrap();
        assert!(context.get_mut().plugin_opt::<ClipToWindow>().is_some());
    }

    #[test]
    fn numbers_in_cells_of_their_own_are_drawn_together() {
        let bar = |ui: &egui::Ui| {
            for n in 0..20 {
                let cell = Rect::from_min_size(pos2(8.0 + 44.0 * n as f32, 6.0), vec2(42.0, 30.0));
                ui.painter().rect_filled(cell, 2.0, Color32::DARK_BLUE);
                let style = CountStyle::Inline(15.0);
                count(ui, cell, n, Some(20), style, Color32::WHITE);
            }
        };
        let (ctx, before) = output(false, 1.0, bar);
        let (each, triangles) = draws(&ctx, &before);
        assert_eq!(each, 40);
        let (ctx, after) = output(true, 1.0, bar);
        assert_eq!(draws(&ctx, &after), (1, triangles));

        // One that its cell cuts stays in it.
        let long = |ui: &egui::Ui| {
            bar(ui);
            let cell = Rect::from_min_size(pos2(8.0, 50.0), vec2(20.0, 30.0));
            count(
                ui,
                cell,
                123_456,
                None,
                CountStyle::Inline(15.0),
                Color32::WHITE,
            );
            bar(ui);
        };
        let (ctx, after) = output(true, 1.0, long);
        assert_eq!(draws(&ctx, &after).0, 3);
        assert!(after.iter().any(|shape| shape.clip_rect.width() == 20.0));
    }

    #[test]
    fn only_what_nothing_is_cut_off_is_clipped_to_the_window() {
        let mut seed = 5_u32;
        let mut random = |most: f32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 65536.0 * most
        };
        let (mut shared, mut kept) = (0, 0);
        for pixels_per_point in [1.0, 1.25, 1.5, 2.0] {
            let mut things = Vec::new();
            for kind in (0..10).cycle().take(2000) {
                let at = pos2(60.0 + random(700.0), 60.0 + random(400.0));
                let size = vec2(3.0 + random(50.0), 3.0 + random(30.0));
                // Around it, or cutting off a little of it.
                let area = Rect::from_min_max(
                    at - vec2(random(6.0) - 1.0, random(6.0) - 1.0),
                    at + size + vec2(random(6.0) - 1.0, random(6.0) - 1.0),
                );
                things.push((kind, at, size, area, random(4.0)));
            }
            let paint = |ui: &egui::Ui| {
                for &(kind, at, size, area, wide) in &things {
                    let painter = ui.painter().with_clip_rect(area);
                    let (rect, red) = (Rect::from_min_size(at, size), Color32::RED);
                    let stroke = Stroke::new(wide, red);
                    let corners = [
                        rect.left_top(),
                        rect.right_center(),
                        rect.left_bottom(),
                        rect.center(),
                    ];
                    match kind {
                        0 => {
                            painter.rect_filled(rect, wide, red);
                        }
                        1 => {
                            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Middle);
                        }
                        2 => {
                            painter.circle_filled(rect.center(), size.min_elem() / 2.0, red);
                        }
                        // Letters: as they are, turned, and underlined.
                        3..=5 => {
                            let text = format!("{:.0}", at.x * 7.0);
                            let font = FontId::proportional(size.y.clamp(8.0, 20.0));
                            let text = painter.layout_no_wrap(text, font, red);
                            let text = TextShape::new(at, text, red);
                            painter.add(match kind {
                                3 => text,
                                4 => text.with_angle(wide / 4.0),
                                _ => text.with_underline(stroke),
                            });
                        }
                        6 => {
                            painter.add(Shape::closed_line(corners.to_vec(), stroke));
                        }
                        7 => {
                            let filled = corners[..3].to_vec();
                            painter.add(Shape::convex_polygon(filled, red, stroke));
                        }
                        8 => {
                            painter.line_segment([corners[0], corners[1]], stroke);
                        }
                        _ => {
                            let mut mesh = Mesh::default();
                            mesh.add_colored_rect(rect, red);
                            painter.add(Shape::mesh(mesh));
                        }
                    }
                }
            };
            let (_, before) = output(false, pixels_per_point, paint);
            let (ctx, after) = output(true, pixels_per_point, paint);
            assert_eq!(before.len(), after.len());
            for (before, after) in before.iter().zip(&after) {
                assert_eq!(before.shape, after.shape);
                if before.clip_rect == after.clip_rect {
                    kept += 1;
                    continue;
                }
                assert_eq!(after.clip_rect, WINDOW);
                shared += 1;
                // Where its triangles really are.
                let free = ClippedShape {
                    clip_rect: Rect::EVERYTHING,
                    shape: before.shape.clone(),
                };
                let area = pixels(before.clip_rect, pixels_per_point).expand(0.5);
                for drawn in ctx.tessellate(vec![free], pixels_per_point) {
                    let Primitive::Mesh(mesh) = drawn.primitive else {
                        continue;
                    };
                    let drawn = mesh.calc_bounds() * pixels_per_point;
                    assert!(
                        area.contains_rect(drawn),
                        "{drawn:?} in {area:?} at {pixels_per_point}: {:?}",
                        before.shape
                    );
                }
            }
        }
        assert!(shared > 1000 && kept > 1000, "{shared} and {kept}");
    }

    #[test]
    fn what_shows_nowhere_or_draws_itself_stays_as_it_is() {
        let nowhere = Rect::from_min_max(pos2(50.0, 50.0), pos2(40.0, 90.0));
        let dot = Shape::circle_filled(pos2(45.0, 70.0), 1.0, Color32::RED);
        assert!(!fits(&dot, nowhere, 1.0));
        assert!(fits(&dot, WINDOW, 1.0));
        let callback = egui::PaintCallback {
            rect: Rect::from_center_size(pos2(45.0, 70.0), vec2(4.0, 4.0)),
            callback: std::sync::Arc::new(()),
        };
        assert!(!fits(&Shape::Callback(callback), WINDOW, 1.0));
        // Nothing at all fits anywhere, and doesn't keep others apart.
        assert!(fits(&Shape::Noop, WINDOW, 1.0));
        assert!(fits(
            &Shape::Vec(vec![Shape::Noop, dot.clone()]),
            WINDOW,
            1.0
        ));
        let other = Rect::from_min_size(pos2(200.0, 200.0), vec2(9.0, 9.0));
        assert!(!fits(&Shape::Vec(vec![Shape::Noop, dot]), other, 1.0));

        // Measuring the marks on the minimap would take longer than a draw.
        let mut marks = Mesh::default();
        for _ in 0..LARGE / 4 {
            marks.add_colored_rect(other, Color32::RED);
        }
        assert!(fits(&Shape::mesh(marks.clone()), WINDOW, 1.0));
        marks.add_colored_rect(other, Color32::RED);
        assert!(!fits(&Shape::mesh(marks), WINDOW, 1.0));
    }
}
