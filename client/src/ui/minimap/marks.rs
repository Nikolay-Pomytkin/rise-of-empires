//! The marks on the minimap: borders, sites, buildings and units.
//!
//! A map has hundreds of trees alone, and a late match as many soldiers.
//! Turning all of them into triangles again for every frame took more time
//! than the panels did. On the minimap a horseman needs a second to cross two
//! pixels, so the marks are drawn five times a second and kept in between.

use std::sync::Arc;

use bevy_egui::egui;
use egui::epaint::Primitive;
use egui::{Id, LayerId, Mesh, Order, Painter, Pos2, Shape};
use shared::EntityId;

/// How long the marks are kept, in seconds.
const KEPT: f64 = 0.2;

/// What the marks were drawn for. When any of it changes they are drawn
/// again at once: the player sees that they did something.
#[derive(Clone, PartialEq, Debug)]
pub struct View {
    /// The diamond's middle, its width and how high it is for that.
    pub place: (Pos2, f32, f32),
    /// The map's digest.
    pub map: u64,
    pub player: shared::PlayerId,
    pub selected: Vec<EntityId>,
}

/// The marks as they were last drawn.
#[derive(Default)]
pub struct Marks {
    drawn: Option<Drawn>,
}

struct Drawn {
    view: View,
    /// The engine's own: how large a point is, and the texture that small
    /// circles are taken from, which grows with the letters in use.
    pixels_per_point: f32,
    atlas: [usize; 2],
    at: f64,
    meshes: Vec<Arc<Mesh>>,
}

impl Marks {
    /// Paint what `draw` paints: as it is now, or as it was a moment ago.
    pub fn paint(&mut self, painter: &Painter, view: View, draw: impl FnOnce(&Painter)) {
        // An area is laid out unseen first.
        if !painter.is_visible() {
            return;
        }
        let ctx = painter.ctx();
        let now = ctx.input(|input| input.time);
        let pixels_per_point = ctx.pixels_per_point();
        let atlas = ctx.fonts(|fonts| fonts.font_image_size());
        let still_good = |drawn: &&Drawn| {
            (0.0..KEPT).contains(&(now - drawn.at))
                && drawn.view == view
                && drawn.pixels_per_point == pixels_per_point
                && drawn.atlas == atlas
        };
        if self.drawn.as_ref().filter(still_good).is_none() {
            self.drawn = Some(Drawn {
                view,
                pixels_per_point,
                atlas,
                at: now,
                meshes: triangles(painter, draw),
            });
        }
        for mesh in self.drawn.iter().flat_map(|drawn| &drawn.meshes) {
            painter.add(Shape::Mesh(Arc::clone(mesh)));
        }
    }
}

/// What `draw` paints, as the triangles the engine would make of it at the
/// end of the frame.
fn triangles(painter: &Painter, draw: impl FnOnce(&Painter)) -> Vec<Arc<Mesh>> {
    let ctx = painter.ctx();
    let aside = LayerId::new(Order::Background, Id::new("minimap marks"));
    let mut solid = painter.clone().with_layer_id(aside);
    // Fading in with the minimap is for the finished marks.
    solid.set_opacity(1.0);
    draw(&solid);
    let shapes = ctx.graphics_mut(|graphics| std::mem::take(graphics.entry(aside)));
    let shapes = shapes.all_entries().cloned().collect();
    ctx.tessellate(shapes, ctx.pixels_per_point())
        .into_iter()
        .filter_map(|clipped| match clipped.primitive {
            Primitive::Mesh(mesh) => Some(Arc::new(mesh)),
            Primitive::Callback(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Color32, Rect};

    const SCREEN: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(800.0, 600.0),
    };

    fn view() -> View {
        View {
            place: (pos2(300.0, 200.0), 232.0, 0.8),
            map: 7,
            player: shared::PlayerId(1),
            selected: vec![EntityId(4)],
        }
    }

    /// A few of each shape the minimap uses, `along` pixels to the right.
    fn some_marks(painter: &Painter, along: f32) {
        for i in 0..40 {
            let at = pos2(200.0 + along + 5.0 * i as f32, 150.0 + 2.0 * i as f32);
            painter.circle_filled(at, 1.6, Color32::DARK_GREEN);
            painter.rect_filled(
                Rect::from_center_size(at, vec2(3.0, 3.0)),
                0.0,
                Color32::RED,
            );
            painter.add(Shape::line(
                vec![at, at + vec2(9.0, 2.0), at + vec2(12.0, 8.0)],
                egui::Stroke::new(1.25_f32, Color32::BLUE),
            ));
        }
    }

    struct Screen {
        ctx: egui::Context,
        marks: Marks,
        time: f64,
        drawn: usize,
    }

    impl Screen {
        fn new() -> Self {
            Self {
                ctx: egui::Context::default(),
                marks: Marks::default(),
                time: 0.0,
                drawn: 0,
            }
        }

        /// One frame, `after` seconds after the last. Gives the triangles the
        /// player sees.
        fn frame(&mut self, after: f64, view: &View, opacity: f32, along: f32) -> Vec<Mesh> {
            self.time += after;
            let mut marks = std::mem::take(&mut self.marks);
            let mut times = 0;
            let seen = self.pass(|painter| {
                let mut painter = painter.clone();
                painter.set_opacity(opacity);
                marks.paint(&painter, view.clone(), |painter| {
                    times += 1;
                    some_marks(painter, along);
                });
            });
            self.marks = marks;
            self.drawn += times;
            seen
        }

        fn pass(&self, paint: impl FnOnce(&Painter)) -> Vec<Mesh> {
            self.ctx.begin_pass(egui::RawInput {
                screen_rect: Some(SCREEN),
                time: Some(self.time),
                ..Default::default()
            });
            paint(&self.ctx.layer_painter(LayerId::background()));
            let output = self.ctx.end_pass();
            let shapes = output.shapes.clone();
            output.drop_without_applying_deltas();
            self.ctx
                .tessellate(shapes, self.ctx.pixels_per_point())
                .into_iter()
                .filter_map(|clipped| match clipped.primitive {
                    Primitive::Mesh(mesh) => Some(mesh),
                    Primitive::Callback(_) => None,
                })
                .collect()
        }
    }

    #[test]
    fn kept_marks_look_as_they_would_painted_straight_onto_the_screen() {
        let mut screen = Screen::new();
        screen.frame(0.0, &view(), 1.0, 0.0);
        let straight = screen.pass(|painter| some_marks(painter, 0.0));
        assert!(!straight.is_empty());
        for _ in 0..3 {
            assert!(screen.frame(0.05, &view(), 1.0, 0.0) == straight);
        }
        assert_eq!(screen.drawn, 1);
    }

    #[test]
    fn marks_are_drawn_again_in_the_first_frame_after_a_fifth_of_a_second() {
        for rate in [144, 60, 30, 12, 4] {
            let frame = 1.0 / f64::from(rate);
            let mut screen = Screen::new();
            let (mut drawn, mut last) = (0, 0.0);
            for _ in 0..10 * rate {
                screen.frame(frame, &view(), 1.0, 0.0);
                if screen.drawn > drawn {
                    let kept = screen.time - last;
                    let due = KEPT - 1e-6..KEPT + frame + 1e-6;
                    assert!(drawn == 0 || due.contains(&kept), "{kept} s at {rate}");
                    (drawn, last) = (screen.drawn, screen.time);
                }
            }
            assert!((38..=50).contains(&drawn), "{drawn} in 10 s at {rate}");
        }
    }

    #[test]
    fn a_new_selection_or_size_shows_in_the_same_frame() {
        let mut screen = Screen::new();
        let before = screen.frame(0.0, &view(), 1.0, 0.0);
        // Nothing the player did: they stay a moment longer.
        assert!(screen.frame(0.01, &view(), 1.0, 30.0) == before);
        let mut views = vec![view(); 4];
        views[0].selected.clear();
        views[1].place.1 = 300.0;
        views[2].map = 8;
        views[3].player = shared::PlayerId(2);
        let mut along = 30.0;
        for changed in views {
            along += 30.0;
            let now = screen.frame(0.01, &changed, 1.0, along);
            let straight = screen.pass(|painter| some_marks(painter, along));
            assert!(now == straight, "{changed:?}");
        }
        // And a match loaded in which less time has passed.
        screen.time = 0.0;
        assert!(screen.frame(0.0, &view(), 1.0, 0.0) == before);
    }

    #[test]
    fn marks_fade_in_with_the_minimap_and_no_slower() {
        let mut screen = Screen::new();
        let solid = screen.frame(0.0, &view(), 1.0, 0.0);
        let mut screen = Screen::new();
        let faint = screen.frame(0.0, &view(), 0.25, 0.0);
        assert!(faint != solid && !faint.is_empty());
        // Kept from the faint frame, and as solid as if they weren't.
        assert!(screen.frame(0.05, &view(), 1.0, 0.0) == solid);
        assert_eq!(screen.drawn, 1);
        // Nothing is kept of a frame in which nobody sees them.
        let mut screen = Screen::new();
        let marks = &mut screen.marks;
        let ctx = screen.ctx.clone();
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(SCREEN),
            ..Default::default()
        });
        let mut unseen = ctx.layer_painter(LayerId::background());
        unseen.set_invisible();
        marks.paint(&unseen, view(), |painter| some_marks(painter, 0.0));
        ctx.end_pass().drop_without_applying_deltas();
        assert!(screen.frame(0.01, &view(), 1.0, 0.0) == solid);
    }
}
