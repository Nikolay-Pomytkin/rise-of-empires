//! Fewer draws for the same interface.
//!
//! Nearly all of the interface is drawn from one picture, the one with the
//! letters in it, and could go to the graphics chip in a few draws. But egui
//! begins another wherever the area that things are clipped to changes, and
//! each number on a panel is clipped to a cell of its own, though it hardly
//! ever reaches the edge. A late match took some sixty draws for its panels,
//! each of them a few dozen calls to the browser.
//!
//! What its area cuts nothing off can be clipped to any area it lies in, and
//! no pixel changes. So neighbours share one: the area of whichever of them
//! is cut, or else the whole window.

use bevy::prelude::Local;
use bevy_egui::{egui, EguiContexts};
use egui::emath::GuiRounding;
use egui::epaint::{ClippedShape, PathShape, RectShape};
use egui::{CornerRadius, Rect, Shape, Vec2};

/// A straight edge is smoothed by half a pixel on either side of it, and at
/// the very end of that nothing shows any more.
const EDGE: f32 = 0.49;

/// No line, circle or framed box reaches further beyond its bounds than this,
/// in pixels.
const SMOOTHED: f32 = 2.0;

/// A mesh with more corners than this takes longer to measure than a draw:
/// the marks on the minimap.
const LARGE: usize = 1000;

/// Have neighbours share their areas from now on.
pub fn install(mut contexts: EguiContexts, mut done: Local<bool>) {
    if *done {
        return;
    }
    if let Ok(ctx) = contexts.ctx_mut() {
        ctx.add_plugin(ShareAreas);
        *done = true;
    }
}

struct ShareAreas;

impl egui::Plugin for ShareAreas {
    fn debug_name(&self) -> &'static str {
        "share areas"
    }

    fn output_hook(&mut self, ctx: &egui::Context, output: &mut egui::FullOutput) {
        share(
            &mut output.shapes,
            ctx.viewport_rect(),
            output.pixels_per_point,
        );
    }
}

/// Neighbours that go into one draw.
struct Run {
    /// The first of them.
    from: usize,
    /// The area of those that are cut by theirs. All of them are clipped to
    /// that. `None` as long as nobody is.
    area: Option<Rect>,
    /// The pixels the others are drawn on.
    drawn: Rect,
    texture: egui::TextureId,
}

/// Clip as many neighbours as possible to the same area.
fn share(shapes: &mut [ClippedShape], window: Rect, pixels_per_point: f32) {
    let within = |drawn, area| within(drawn, area, pixels_per_point);
    let mut run: Option<Run> = None;
    for number in 0..shapes.len() {
        let ClippedShape { clip_rect, shape } = &shapes[number];
        // egui leaves out what is clipped to nothing.
        if !clip_rect.is_positive() {
            continue;
        }
        let (own, texture) = (*clip_rect, shape.texture_id());
        let whole = bounds(shape, pixels_per_point).filter(|drawn| within(*drawn, own));
        let next = match whole {
            Some(drawn) => (None, drawn),
            None => (Some(own), Rect::NOTHING),
        };
        if let Some(run) = &mut run {
            // Another picture is another draw anyway.
            let area = run.area.or(next.0);
            let together = run.texture == texture
                && next.0.is_none_or(|own| area == Some(own))
                && area.is_none_or(|area| within(run.drawn, area) && within(next.1, area));
            if together {
                (run.area, run.drawn) = (area, run.drawn.union(next.1));
                continue;
            }
        }
        let begins = Run {
            from: number,
            area: next.0,
            drawn: next.1,
            texture,
        };
        if let Some(over) = run.replace(begins) {
            clip(&mut shapes[over.from..number], over.area.unwrap_or(window));
        }
    }
    if let Some(last) = run {
        clip(&mut shapes[last.from..], last.area.unwrap_or(window));
    }
}

fn clip(shapes: &mut [ClippedShape], area: Rect) {
    for shape in shapes {
        if shape.clip_rect.is_positive() {
            shape.clip_rect = area;
        }
    }
}

/// The pixels that `shape` is drawn on. `None` if they can't be told, or not
/// faster than it is drawn.
fn bounds(shape: &Shape, pixels_per_point: f32) -> Option<Rect> {
    let (drawn, beyond) = match shape {
        // It draws itself, and is told the area.
        Shape::Callback(_) => return None,
        Shape::Vec(shapes) => {
            return shapes.iter().try_fold(Rect::NOTHING, |all, shape| {
                Some(all.union(bounds(shape, pixels_per_point)?))
            });
        }
        Shape::Mesh(mesh) if mesh.vertices.len() > LARGE => return None,
        Shape::Mesh(mesh) => (mesh.calc_bounds(), 0.0),
        Shape::Text(text) if text.angle != 0.0 || !text.underline.is_empty() => return None,
        // Letters are drawn as they are, from a whole pixel on.
        Shape::Text(text) => {
            let pos = text.pos.round_to_pixels(pixels_per_point);
            (text.galley.mesh_bounds.translate(pos.to_vec2()), 0.0)
        }
        Shape::Path(path) => return Some(outline(path, pixels_per_point)),
        Shape::Rect(rect) if is_plain(rect, pixels_per_point) => {
            (rect.rect.round_to_pixels(pixels_per_point), EDGE)
        }
        _ => (shape.visual_bounding_rect(), SMOOTHED),
    };
    Some((drawn * pixels_per_point).expand(beyond))
}

/// Whether a box is nothing but filled, and has straight edges: those lie
/// between two pixels.
fn is_plain(rect: &RectShape, pixels_per_point: f32) -> bool {
    let CornerRadius { nw, ne, sw, se } = rect.corner_radius;
    // egui draws corners a little rounder than it is asked to.
    let round = 2.0 * (f32::from(nw.max(ne).max(sw).max(se)) + 0.4);
    rect.stroke.is_empty()
        && rect.angle == 0.0
        && rect.blur_width == 0.0
        && rect.round_to_pixels != Some(false)
        // It may lose a pixel to the rounding. A thin one is drawn as a line.
        && rect.rect.size().min_elem() * pixels_per_point
            > (round * pixels_per_point + 1.0).max(2.0)
}

/// The pixels that an outline is drawn on, filled or not. The edges on both
/// sides of a corner are carried on until they meet, which is the further out
/// the sharper it is.
fn outline(path: &PathShape, pixels_per_point: f32) -> Rect {
    let (points, stroke) = (&path.points, &path.stroke);
    let reach = if stroke.is_empty() {
        0.5
    } else {
        // At the open ends of a line one more pixel is smoothed.
        stroke.width * pixels_per_point + 1.5
    };
    let last = points.len().saturating_sub(1);
    let mut drawn = Rect::NOTHING;
    for (number, &corner) in points.iter().enumerate() {
        let before = match number {
            0 if path.closed => points[last],
            0 => corner,
            _ => points[number - 1],
        };
        let after = match number {
            _ if number < last => points[number + 1],
            _ if path.closed => points[0],
            _ => corner,
        };
        let onward = (corner - before).normalized() + (after - corner).normalized();
        let reach = reach / (onward.length() / 2.0);
        drawn = drawn.union(Rect::from_center_size(
            corner * pixels_per_point,
            Vec2::splat(2.0 * reach),
        ));
    }
    drawn
}

/// Whether clipping to `area` cuts nothing off what is `drawn` on these
/// pixels.
fn within(drawn: Rect, area: Rect, pixels_per_point: f32) -> bool {
    // The area is cut to whole pixels, and a pixel is drawn if its middle is.
    let area = pixels(area, pixels_per_point).expand(0.5);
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
    use super::super::theme;
    use super::super::top_bar::{count, CountStyle};
    use super::*;
    use bevy::prelude::{App, Update};
    use bevy_egui::{EguiContext, EguiUserTextures, PrimaryEguiContext};
    use egui::epaint::{Primitive, TextShape};
    use egui::{pos2, vec2, Color32, FontId, Mesh, Stroke};
    use std::f32::consts::TAU;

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
        ctx.set_fonts(theme::fonts());
        if shared {
            ctx.add_plugin(ShareAreas);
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
    fn in_the_game_neighbours_share_their_areas() {
        let mut app = App::new();
        app.init_resource::<EguiUserTextures>()
            .add_systems(Update, install);
        // Nothing is drawn on yet.
        app.update();
        let panels = app.world_mut().spawn(PrimaryEguiContext).id();
        app.update();
        let mut context = app.world_mut().get_mut::<EguiContext>(panels).unwrap();
        assert!(context.get_mut().plugin_opt::<ShareAreas>().is_some());
    }

    #[test]
    fn numbers_in_cells_of_their_own_are_drawn_together() {
        let bar = |ui: &egui::Ui| {
            for n in 0..20 {
                let cell = Rect::from_min_size(pos2(8.0 + 44.0 * n as f32, 6.0), vec2(42.0, 30.0));
                ui.painter().rect_filled(cell, 2.0, Color32::DARK_BLUE);
                let style = match n % 2 {
                    0 => CountStyle::Inline(15.0),
                    _ => CountStyle::Stacked,
                };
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
        assert!(after.iter().any(|shape| shape.clip_rect.right() == 28.0));
    }

    #[test]
    fn numbers_are_drawn_with_the_panel_they_are_on() {
        let area = Rect::from_min_size(pos2(100.0, 100.0), vec2(400.0, 40.0));
        let panel = |ui: &egui::Ui| {
            for n in 0..8 {
                let cell = Rect::from_min_size(
                    area.min + vec2(4.0 + 48.0 * n as f32, 5.0),
                    vec2(42.0, 30.0),
                );
                // What is under it reaches over the edge of the panel.
                let painter = ui.painter().with_clip_rect(area);
                painter.rect_filled(cell.expand2(vec2(2.0, 20.0)), 0.0, Color32::DARK_BLUE);
                count(
                    ui,
                    cell,
                    n,
                    Some(20),
                    CountStyle::Inline(15.0),
                    Color32::WHITE,
                );
            }
        };
        let (ctx, before) = output(false, 1.0, panel);
        let (each, triangles) = draws(&ctx, &before);
        assert_eq!(each, 16);
        let (ctx, after) = output(true, 1.0, panel);
        assert_eq!(draws(&ctx, &after), (1, triangles));
        assert!(after.iter().all(|shape| shape.clip_rect == area));
    }

    #[test]
    fn rows_that_fill_their_areas_are_drawn_with_their_panel() {
        let area = Rect::from_min_size(pos2(0.0, 80.0), vec2(300.0, 200.0));
        let log = |ui: &egui::Ui| {
            let panel = ui.painter().with_clip_rect(area);
            panel.rect_filled(area.expand(3.0), 4.0, Color32::DARK_BLUE);
            for n in 0..6 {
                let corner = pos2(12.3, 90.4 + 21.7 * n as f32);
                let row = Rect::from_min_size(corner, vec2(270.0, 19.0));
                let painter = ui.painter().with_clip_rect(row);
                painter.rect_filled(row, 2.0, Color32::DARK_RED);
                let mark = row.left_center() + vec2(7.0, 0.0);
                theme::paint_diamond(&painter, mark, 3.5, Color32::RED);
                painter.text(
                    row.left_center() + vec2(16.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    "A farm was lost",
                    FontId::proportional(13.0),
                    Color32::WHITE,
                );
            }
        };
        for pixels_per_point in [1.0, 1.25, 1.5, 2.0] {
            let (ctx, before) = output(false, pixels_per_point, log);
            let (each, triangles) = draws(&ctx, &before);
            assert_eq!(each, 7);
            let (ctx, after) = output(true, pixels_per_point, log);
            assert_eq!(draws(&ctx, &after), (1, triangles));
            assert!(after.iter().all(|shape| shape.clip_rect == area));
        }
    }

    #[test]
    fn neighbours_share_the_area_of_whoever_is_cut() {
        let thing = |x: f32, y: f32, area: Rect| ClippedShape {
            clip_rect: area,
            shape: Shape::circle_filled(pos2(x, y), 1.0, Color32::RED),
        };
        let around = |x: f32, y: f32| Rect::from_center_size(pos2(x, y), vec2(20.0, 20.0));
        let shared = |mut shapes: Vec<ClippedShape>| {
            share(&mut shapes, WINDOW, 1.0);
            let areas = shapes.iter().map(|shape| shape.clip_rect);
            areas.collect::<Vec<_>>()
        };
        let free = |x: f32| thing(x, 40.0, around(x, 40.0));
        // It cuts what lies on its lower edge.
        let area = Rect::from_min_max(pos2(30.0, 20.0), pos2(80.0, 60.0));
        let cut = || thing(50.0, 60.0, area);
        assert_eq!(shared(vec![free(40.0), free(300.0)]), [WINDOW; 2]);
        assert_eq!(shared(vec![free(40.0), cut(), free(70.0)]), [area; 3]);
        // Whoever lies elsewhere has nothing to do with them, before or after.
        let some = vec![free(90.0), cut(), free(70.0), free(90.0), free(300.0)];
        assert_eq!(shared(some), [WINDOW, area, area, WINDOW, WINDOW]);
        // Two who are cut by different areas.
        let other = area.translate(vec2(0.0, 40.0));
        let some = vec![cut(), free(70.0), thing(50.0, 100.0, other)];
        assert_eq!(shared(some), [area, area, other]);
        // What is clipped to nothing stays away, and between nobody.
        let nowhere = Rect::from_min_max(pos2(50.0, 50.0), pos2(40.0, 90.0));
        let some = vec![cut(), thing(45.0, 70.0, nowhere), free(70.0)];
        assert_eq!(shared(some), [area, nowhere, area]);
        // Another picture is a draw of its own: nobody is held to that area.
        let mut picture = Mesh::with_texture(egui::TextureId::User(3));
        let whole = Rect::from_min_size(egui::Pos2::ZERO, vec2(1.0, 1.0));
        picture.add_rect_with_uv(around(70.0, 40.0).shrink(3.0), whole, Color32::WHITE);
        let picture = ClippedShape {
            clip_rect: around(70.0, 40.0),
            shape: Shape::mesh(picture),
        };
        let some = vec![cut(), picture, free(70.0)];
        assert_eq!(shared(some), [area, WINDOW, WINDOW]);
    }

    #[test]
    fn nobody_shares_an_area_that_cuts_something_else_off() {
        const KINDS: usize = 18;
        let mut seed = 5_u32;
        let mut random = |most: f32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) as f32 / 65536.0 * most
        };
        let (mut shared, mut kept) = ([0; KINDS], 0);
        for pixels_per_point in [1.0, 1.25, 1.5, 2.0, 3.0] {
            let mut things = Vec::new();
            let mut panel = WINDOW;
            for (number, kind) in (0..KINDS).cycle().take(200 * KINDS).enumerate() {
                if number % 8 == 0 {
                    let corner = pos2(random(700.0), random(450.0));
                    panel = Rect::from_min_size(corner, vec2(150.0, 100.0));
                }
                let at = panel.min + vec2(random(130.0), random(90.0));
                let size = vec2(3.0 + random(50.0), 3.0 + random(30.0));
                // Around it, or cutting off a little of it.
                let own = Rect::from_min_max(
                    at - vec2(random(6.0) - 1.0, random(6.0) - 1.0),
                    at + size + vec2(random(6.0) - 1.0, random(6.0) - 1.0),
                );
                let area = match number % 7 {
                    0..=1 => panel,
                    2 => Rect::from_min_size(at, size),
                    _ => own,
                };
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
                        9 => {
                            let filled = corners[..3].to_vec();
                            painter.add(Shape::convex_polygon(filled, red, Stroke::NONE));
                        }
                        10 => {
                            painter.add(Shape::line(corners.to_vec(), stroke));
                        }
                        11 => {
                            painter.rect(rect, 0.0, red, stroke, egui::StrokeKind::Outside);
                        }
                        // Twelve corners, none of them sharp.
                        12 => {
                            let corner =
                                |n| rect.center() + 8.0 * Vec2::angled(n as f32 * TAU / 12.0);
                            painter.add(Shape::closed_line((0..12).map(corner).collect(), stroke));
                        }
                        // Boxes: turned, blurred, beside the pixels and thin.
                        13..=16 => {
                            let filled = RectShape::filled(rect, 0.0, red);
                            painter.add(match kind {
                                13 => filled.with_angle(wide),
                                14 => filled.with_blur_width(wide),
                                15 => filled.with_round_to_pixels(false),
                                _ => {
                                    let thin = Rect::from_min_size(at, vec2(size.x, wide / 2.0));
                                    RectShape::filled(thin, 0.0, red)
                                }
                            });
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
            assert!(draws(&ctx, &after).0 < draws(&ctx, &before).0);
            assert_eq!((before.len(), after.len()), (things.len(), things.len()));
            for ((before, after), thing) in before.iter().zip(&after).zip(&things) {
                assert_eq!(before.shape, after.shape);
                if before.clip_rect == after.clip_rect {
                    kept += 1;
                    continue;
                }
                shared[thing.0] += 1;
                // Where its triangles really are.
                let free = ClippedShape {
                    clip_rect: Rect::EVERYTHING,
                    shape: before.shape.clone(),
                };
                for drawn in ctx.tessellate(vec![free], pixels_per_point) {
                    let Primitive::Mesh(mesh) = drawn.primitive else {
                        continue;
                    };
                    let drawn = mesh.calc_bounds() * pixels_per_point;
                    for area in [before.clip_rect, after.clip_rect] {
                        // To the middle of the next pixel, or as good as.
                        let area = pixels(area, pixels_per_point).expand(0.501);
                        assert!(
                            area.contains_rect(drawn),
                            "{drawn:?} in {area:?} at {pixels_per_point}: {:?}",
                            before.shape
                        );
                    }
                }
            }
        }
        // Nobody knows where turned and underlined letters are.
        for (kind, shared) in shared.into_iter().enumerate() {
            assert_eq!(shared > 10, ![4, 5].contains(&kind), "{kind}: {shared}");
        }
        assert!(kept > 1000, "{kept}");
    }

    /// Whether clipping `shape` to `area` cuts nothing off it.
    fn fits(shape: &Shape, area: Rect, pixels_per_point: f32) -> bool {
        let drawn = bounds(shape, pixels_per_point);
        drawn.is_some_and(|drawn| within(drawn, area, pixels_per_point))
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
        let callback = Shape::Callback(callback);
        assert!(!fits(&callback, WINDOW, 1.0));
        assert!(!fits(&Shape::Vec(vec![dot.clone(), callback]), WINDOW, 1.0));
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
