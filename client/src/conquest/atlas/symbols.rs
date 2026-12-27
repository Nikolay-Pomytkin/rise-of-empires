use std::sync::Arc;

use egui::{FontId, Galley, Painter, Shape};

use super::*;

pub(super) struct Label {
    pub index: usize,
    pub rect: Rect,
    words: Arc<Galley>,
}

impl Label {
    // All leaders go beneath all pins and plaques.
    pub fn leader(&self, p: &Painter, pin: &Pin) {
        let at = self.rect.clamp(pin.at);
        if at.distance(pin.at) > pin.radius + 8. {
            let start = pin.at + (at - pin.at).normalized() * (pin.radius + 3.);
            p.line_segment([start, at], (2., INK_DEEP));
            p.line_segment([start, at], (1., PARCHMENT));
        }
    }

    pub fn paint(&self, p: &Painter, pin: &Pin, hover: bool) {
        let strong = hover || pin.important();
        let ink = if strong { GOLD_BRIGHT } else { PARCHMENT };
        let bg = if strong {
            INK_DEEP
        } else {
            INK_DEEP.gamma_multiply(0.83)
        };
        p.rect_filled(self.rect, 3, bg);
        if strong {
            let rim = if hover || pin.selected || pin.source {
                GOLD
            } else {
                GOLD_DIM
            };
            p.rect_stroke(self.rect, 3, Stroke::new(1., rim), StrokeKind::Inside);
        }
        p.galley_with_override_text_color(
            self.rect.center() - self.words.size() / 2.,
            Arc::clone(&self.words),
            ink,
        );
    }
}

fn place(at: Pos2, pad: f32, size: Vec2, free: Rect, occupied: &[Rect]) -> Option<Rect> {
    // Prefer a short caption. In the European cluster, try the open space
    // diagonally offshore before suppressing a lower-priority name.
    let margin = size * 0.5 + Vec2::splat(pad);
    let mut fallback = None;
    for more in [0., 14., 28.] {
        let x = margin.x + more;
        let y = margin.y + more;
        for delta in [
            vec2(0., y),
            vec2(0., -y),
            vec2(x, 0.),
            vec2(-x, 0.),
            vec2(-x, y),
            vec2(x, y),
            vec2(-x, -y),
            vec2(x, -y),
        ] {
            let rect = Rect::from_center_size(at + delta, size);
            if free.contains_rect(rect) && !occupied.iter().any(|r| r.intersects(rect)) {
                let leader = Rect::from_two_pos(at, rect.clamp(at));
                if !occupied
                    .iter()
                    .any(|r| !r.contains(at) && r.intersects(leader))
                {
                    return Some(rect);
                }
                fallback.get_or_insert(rect);
            }
        }
    }
    fallback
}

pub(super) fn layout(
    ui: &egui::Ui,
    board: &Board,
    pins: &[Pin],
    rect: Rect,
    nav: Rect,
    scale: f32,
) -> Vec<Label> {
    let mut occupied = vec![nav.expand(5.)];
    let mut order = Vec::new();
    for (i, pin) in pins.iter().enumerate() {
        let extent = pin.radius
            + if pin.important() || pin.capital {
                5.
            } else {
                2.
            };
        occupied.push(Rect::from_center_size(pin.at, Vec2::splat(extent * 2.)));
        if rect.contains(pin.at)
            && (pin.important() || pin.capital || pin.army || pin.fort || scale >= 1.05)
        {
            order.push(i);
        }
    }
    order.sort_by_key(|&i| {
        let pin = &pins[i];
        (
            !pin.selected,
            !pin.source,
            !pin.adjacent,
            !pin.home,
            !pin.capital,
            !pin.army,
        )
    });
    let mut labels = Vec::new();
    for index in order {
        let pin = &pins[index];
        let Some(province) = board.provinces().get(&pin.region.id) else {
            continue;
        };
        let size = (11. + scale).clamp(11.5, 14.);
        let words = ui.painter().layout_no_wrap(
            province.name.clone(),
            FontId::proportional(size),
            PARCHMENT,
        );
        let gap = pin.radius
            + if pin.important() || pin.capital {
                6.
            } else {
                3.
            };
        if let Some(bounds) = place(
            pin.at,
            gap,
            words.size() + vec2(12., 5.),
            rect.shrink(4.),
            &occupied,
        ) {
            occupied.push(bounds.expand(3.));
            labels.push(Label {
                index,
                rect: bounds,
                words,
            });
        }
    }
    labels
}

pub(super) fn marker(p: &Painter, pin: &Pin, hover: bool) {
    let at = pin.at;
    let r = pin.radius;
    let selected = hover || pin.selected;
    let rim = if selected || pin.home || pin.source {
        GOLD_BRIGHT
    } else if pin.adjacent || pin.capital {
        GOLD
    } else {
        PARCHMENT
    };
    if selected || pin.source {
        p.circle_stroke(at, r + 3.7, (2.4, INK_DEEP));
        p.circle_stroke(at, r + 3.7, (1.4, rim));
    }
    if pin.owner.is_none() && !pin.fort && !pin.army && !pin.capital {
        let d = if selected { r.min(6.) } else { r };
        let fill = if pin.adjacent || selected {
            GOLD_BRIGHT
        } else {
            PARCHMENT
        };
        p.add(Shape::convex_polygon(
            vec![
                at + vec2(-d, 0.),
                at + vec2(0., -d),
                at + vec2(d, 0.),
                at + vec2(0., d),
            ],
            fill,
            Stroke::new(1.5, INK_DEEP),
        ));
        return;
    }
    p.circle_filled(at + vec2(0., 1.), r + 1.7, INK_DEEP);
    p.circle_filled(at, r, pin.owner.unwrap_or(INK));
    p.circle_stroke(at, r, (1.25, rim));
    if pin.capital {
        let mid = if pin.fort {
            at - vec2(0., r * 0.16)
        } else {
            at
        };
        crown(p, mid + vec2(0., 0.8), r * 0.76, INK_DEEP);
        crown(p, mid, r * 0.74, GOLD_BRIGHT);
    }
    if pin.army {
        let (base, h) = if pin.capital || pin.fort {
            (at + vec2(r * 0.7, -r * 0.25), r * 1.22)
        } else {
            (at + vec2(-r * 0.27, r * 0.58), r * 1.18)
        };
        let top = base - vec2(0., h);
        p.line_segment([base, top], (2.7, INK_DEEP));
        p.line_segment([base, top], (1.1, PARCHMENT));
        p.add(Shape::convex_polygon(
            vec![
                top,
                top + vec2(h * 0.76, h * 0.25),
                top + vec2(0., h * 0.55),
            ],
            if pin.home { GOLD_BRIGHT } else { PARCHMENT },
            Stroke::new(0.8, INK_DEEP),
        ));
    }
    if pin.fort {
        let mid = if pin.capital {
            at + vec2(0., r * 0.66)
        } else {
            at
        };
        let wide = r * 0.63;
        let unit = wide * 0.4;
        let wall = Rect::from_center_size(mid + vec2(0., unit / 2.), vec2(wide * 2., unit * 2.));
        p.rect_filled(wall.expand(1.), 0, INK_DEEP);
        p.rect_filled(wall, 0, PARCHMENT);
        for i in [-2., 0., 2.] {
            p.rect_filled(
                Rect::from_center_size(mid + vec2(i * unit, -unit), Vec2::splat(unit)),
                0,
                PARCHMENT,
            );
        }
        p.rect_filled(
            Rect::from_center_size(mid + vec2(0., unit), Vec2::splat(unit)),
            0,
            INK_DEEP,
        );
    }
}

pub(super) fn crown(p: &Painter, at: Pos2, r: f32, ink: Color32) {
    let a = at + vec2(-0.75 * r, 0.35 * r);
    let b = at + vec2(0.75 * r, 0.35 * r);
    for tip in [vec2(-r, -0.55 * r), vec2(0., -0.83 * r), vec2(r, -0.55 * r)] {
        p.add(Shape::convex_polygon(
            vec![a, b, at + tip],
            ink,
            Stroke::NONE,
        ));
    }
    let drop = vec2(0., 0.25 * r);
    p.line_segment([a + drop, b + drop], (1.2, ink));
}
