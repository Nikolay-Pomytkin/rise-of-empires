//! The menu's tiles: a painted picture (or a mark, for an order), with the
//! name under it and what it costs or waits for, where the tile is large
//! enough to read them. In a small window the picture has the tile to
//! itself, and the tooltip says the rest.

use std::sync::Arc;

use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Stroke, Vec2,
};

use super::{capitalised, cost, paint_cell, palette, theme, tutorial_glow, Tile, SHORT_RED};

/// The smallest picture worth making room for words under.
const PICTURE_LEAST: f32 = 40.0;
/// How much of a picture's foot may run under the words. The painted icons
/// have nothing there but ground.
const PICTURE_UNDER_WORDS: f32 = 0.1;
/// Between the words and the tile's sides.
const WORDS_MARGIN: f32 = 2.5;
/// The smallest type a name shrinks to before it is cut short, and a price
/// before it goes on two lines.
const SMALLEST: f32 = 8.5;
const SMALLEST_PRICE: f32 = 7.5;

/// A name's size, and that of the line under it, in tiles this wide.
fn name_size(width: f32) -> f32 {
    (width * 0.138).clamp(10.0, 14.0)
}

fn note_size(width: f32) -> f32 {
    (width * 0.124).clamp(9.5, 13.0)
}

/// How much a tile says under its picture.
#[derive(Clone, Copy, PartialEq)]
enum Level {
    /// The name, and under it the price or what the tile waits for.
    Price,
    Name,
    /// Names too long for one line, a wonder's. Their prices are too: the
    /// tooltip and the catalog have them.
    LongName,
}

impl Level {
    fn least_width(self) -> f32 {
        match self {
            Level::Price => 72.0,
            Level::Name | Level::LongName => 56.0,
        }
    }
}

/// The words under a grid's pictures. They are laid out for all its tiles
/// at once, so that every picture is as tall as the next.
pub(super) struct Words {
    height: f32,
    tiles: Vec<Laid>,
}

impl Words {
    /// As much as tiles of this `size` have room for: nothing where the
    /// picture would get too small to tell what it is.
    pub(super) fn plan(painter: &Painter, tiles: &[&Tile], size: Vec2, long_names: bool) -> Self {
        let levels: &[Level] = if long_names {
            &[Level::LongName]
        } else {
            &[Level::Price, Level::Name]
        };
        for &level in levels.iter().filter(|level| size.x >= level.least_width()) {
            let mut laid: Vec<_> = tiles
                .iter()
                .map(|tile| Laid::new(painter, tile, size.x, level))
                .collect();
            // A price on two lines may be too much for a low tile. That one
            // does without, not all of them.
            for all_prices in [true, false] {
                if !all_prices {
                    laid.iter_mut().for_each(Laid::drop_a_long_price);
                }
                let height = laid.iter().map(Laid::height).fold(0.0, f32::max).ceil() + 4.0;
                if size.y - height >= PICTURE_LEAST {
                    return Self {
                        height,
                        tiles: laid,
                    };
                }
            }
        }
        Self {
            height: 0.0,
            tiles: Vec::new(),
        }
    }

    /// Paint `tile`, the grid's `index`th, over `rect`.
    pub(super) fn paint_tile(
        &self,
        ui: &egui::Ui,
        index: usize,
        rect: Rect,
        tile: &Tile,
        hovered: bool,
        press: Option<f32>,
    ) {
        if tile.icon.is_none() && tile.mark.is_none() {
            // Its picture isn't there yet: the name in its place.
            paint_cell(ui, rect, tile, hovered);
            return;
        }
        let hovered = hovered && tile.enabled;
        let usable = tile.enabled || tile.selected;
        let painter = ui.painter();
        let fill = if tile.selected {
            palette::CARD_SELECTED
        } else if hovered {
            palette::BUTTON_HOVER
        } else {
            palette::PLAQUE
        };
        painter.rect_filled(rect, 0.0, fill);
        let words = rect.with_min_y(rect.bottom() - self.height);
        let picture = rect
            .shrink(1.0)
            .with_max_y(words.top().min(rect.bottom() - 1.0));
        if let Some(art) = tile.icon {
            let waits = tile.blocker.is_some() || tile.pin.is_some();
            let tint = match (usable, hovered) {
                (true, true) => Color32::WHITE,
                (true, false) => Color32::from_gray(225),
                // Only the price is in the way: the red says so.
                (false, _) if !waits => Color32::from_gray(150),
                (false, _) => Color32::from_gray(95),
            };
            let under = if self.height > 0.0 {
                PICTURE_UNDER_WORDS
            } else {
                0.0
            };
            paint_picture(painter, picture, art, tint, under);
        } else if let Some(mark) = tile.mark {
            let field = if usable {
                Color32::from_rgb(26, 50, 70)
            } else {
                Color32::from_rgb(17, 31, 43)
            };
            painter.rect_filled(picture, 0.0, field);
            let radius = (picture.height() * 0.3).min(picture.width() * 0.26);
            // Only the order glyph moves. Its frame, key and text stay put.
            let mut depth = 0.0;
            if let Some(t) = press {
                let travel = (t / 0.3).min((1.0 - t) / 0.7);
                depth = travel * (2.0 - travel);
                for i in 0..5 {
                    let y = picture.top() + i as f32;
                    let shade = (100.0 - 20.0 * i as f32) * (1.0 - t).powi(2);
                    painter.hline(
                        picture.x_range(),
                        y,
                        Stroke::new(1., Color32::from_black_alpha(shade as u8)),
                    );
                }
            }
            let center = picture.center() + vec2(0., 2.0 * depth);
            mark.paint(painter, center, radius * (1.0 - 0.06 * depth), usable);
        }
        if let Some(laid) = self.tiles.get(index) {
            let ink = if tile.selected || hovered {
                palette::GOLD_BRIGHT
            } else if usable {
                palette::PARCHMENT
            } else {
                Color32::from_rgb(178, 170, 148)
            };
            painter.hline(
                words.x_range(),
                words.top(),
                Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.6)),
            );
            laid.paint(&painter.with_clip_rect(words), words, ink);
        }
        paint_state(ui, rect, picture, tile, hovered);
    }
}

/// One tile's words.
struct Laid {
    /// In the colour it is painted with.
    name: Arc<Galley>,
    under: Under,
}

enum Under {
    Nothing,
    Price(cost::Fitted),
    Words(Arc<Galley>),
}

impl Laid {
    fn new(painter: &Painter, tile: &Tile, width: f32, level: Level) -> Self {
        let room = width - 2.0 * WORDS_MARGIN;
        let ink = Color32::PLACEHOLDER;
        let name = match level {
            Level::LongName => on_two_lines(painter, &tile.title, name_size(width), room, ink),
            _ => one_line(painter, &tile.title, name_size(width), room, ink),
        };
        let size = note_size(width);
        let under = match (level, tile.price) {
            (Level::Name | Level::LongName, _) => Under::Nothing,
            _ if !tile.subtitle.is_empty() => {
                let ink = if tile.blocker.is_some() || tile.pin.is_some() {
                    palette::GOLD
                } else {
                    palette::PARCHMENT_DIM
                };
                Under::Words(reason(painter, &tile.subtitle, size, room, ink))
            }
            (_, Some(price)) => {
                let ink = palette::PARCHMENT;
                Under::Price(cost::fit(
                    painter,
                    &price,
                    ink,
                    &tile.short,
                    room,
                    size,
                    SMALLEST_PRICE,
                ))
            }
            _ => match &tile.refund {
                Some(refund) => Under::Price(cost::fit_refund(
                    painter,
                    refund,
                    room,
                    size,
                    SMALLEST_PRICE,
                )),
                None => Under::Nothing,
            },
        };
        Self { name, under }
    }

    fn drop_a_long_price(&mut self) {
        if matches!(&self.under, Under::Price(price) if price.lines() > 1) {
            self.under = Under::Nothing;
        }
    }

    fn height(&self) -> f32 {
        self.name.size().y
            + match &self.under {
                Under::Nothing => 0.0,
                Under::Price(price) => price.height(),
                Under::Words(words) => words.size().y,
            }
    }

    fn paint(&self, painter: &Painter, rect: Rect, ink: Color32) {
        let center = rect.center();
        let mut top = center.y - self.height() / 2.0;
        // A name on two lines is laid out around its middle.
        let left = center.x - self.name.rect.center().x;
        painter.galley(pos2(left, top), self.name.clone(), ink);
        top += self.name.size().y;
        match &self.under {
            Under::Nothing => {}
            Under::Price(price) => price.paint(painter, pos2(center.x, top)),
            Under::Words(words) => {
                painter.galley(
                    pos2(center.x - words.size().x / 2.0, top),
                    words.clone(),
                    ink,
                );
            }
        }
    }
}

/// `text` on one line `room` wide, in smaller type if that is what it takes
/// and, past the smallest, cut short.
pub(super) fn one_line(
    painter: &Painter,
    text: &str,
    largest: f32,
    room: f32,
    ink: Color32,
) -> Arc<Galley> {
    let mut size = largest;
    loop {
        let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), ink);
        if galley.size().x <= room {
            return galley;
        }
        if size <= SMALLEST {
            break;
        }
        size = (size - 0.5).max(SMALLEST);
    }
    let font = FontId::proportional(SMALLEST);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(1.0));
    painter.layout_job(job)
}

/// `text` on up to two lines, small enough to break only between words.
pub(super) fn on_two_lines(
    painter: &Painter,
    text: &str,
    largest: f32,
    room: f32,
    ink: Color32,
) -> Arc<Galley> {
    let mut size = largest;
    loop {
        let font = FontId::proportional(size);
        let whole_words = text.split(' ').all(|word| {
            let word = painter.layout_no_wrap(word.to_owned(), font.clone(), ink);
            word.size().x <= room
        });
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, ink, room);
        job.halign = egui::Align::Center;
        job.wrap.max_rows = 2;
        let galley = painter.layout_job(job);
        if (whole_words && !galley.elided) || size <= SMALLEST {
            return galley;
        }
        size = (size - 0.5).max(SMALLEST);
    }
}

/// What a tile waits for: "Needs Market Days", or where that is too long,
/// "Market Days". An age can do without its last word too: "Enlightenment".
pub(super) fn reason(
    painter: &Painter,
    text: &str,
    size: f32,
    room: f32,
    ink: Color32,
) -> Arc<Galley> {
    let thing = ["Needs the ", "Needs a ", "Needs an ", "Needs "]
        .iter()
        .find_map(|needs| text.strip_prefix(needs))
        .map_or_else(|| text.to_owned(), capitalised);
    let least = thing.strip_suffix(" Age").unwrap_or(&thing);
    for words in [text, &thing] {
        let font = FontId::proportional(size);
        let line = painter.layout_no_wrap(words.to_owned(), font, ink);
        if line.size().x <= room {
            return line;
        }
    }
    one_line(painter, least, size, room, ink)
}

/// The whole picture, as large as `area` takes it, with up to `under` of its
/// foot below the area. Beside it its ground goes on: a strip along each
/// edge, mirrored and drawn out.
pub(super) fn paint_picture(
    painter: &Painter,
    area: Rect,
    art: theme::Portrait,
    tint: Color32,
    under: f32,
) {
    let painter = painter.with_clip_rect(area);
    let side = (area.height() / (1.0 - under)).min(area.width());
    let top = if side < area.height() {
        area.center().y - side / 2.0
    } else {
        area.top()
    };
    let whole = Rect::from_min_size(pos2(area.center().x - side / 2.0, top), vec2(side, side));
    // Half a pixel in from the edge of a picture 192 across. The strips are
    // narrow, because further in there is more than ground.
    let (near, far) = (0.003, 0.997);
    let strip = 0.045;
    let uv = |x: (f32, f32), y: (f32, f32)| Rect::from_min_max(pos2(x.0, y.0), pos2(x.1, y.1));
    let all = (0.0, 1.0);
    for (rect, uv) in [
        (area.with_max_x(whole.left()), uv((near + strip, near), all)),
        (area.with_min_x(whole.right()), uv((far, far - strip), all)),
        (area.with_max_y(whole.top()), uv(all, (near + strip, near))),
        (area.with_min_y(whole.bottom()), uv(all, (far, far - strip))),
    ] {
        if rect.width() > 0.0 && rect.height() > 0.0 {
            // As tall (or as wide) as the picture, so the two line up.
            let rect = if rect.height() >= area.height() {
                rect.with_max_y(whole.bottom())
            } else {
                rect
            };
            painter.image(art.base, rect, uv, tint);
        }
    }
    art.paint(&painter, whole, tint);
}

/// How a tile stands, over its `picture`: under way, short of resources, how
/// many are queued, pinned. Then its key and its edge.
pub(super) fn paint_state(ui: &egui::Ui, rect: Rect, picture: Rect, tile: &Tile, hovered: bool) {
    let painter = ui.painter();
    if let Some(progress) = tile.progress {
        let strip = picture.with_min_y(picture.bottom() - 3.0);
        painter.rect_filled(strip, 0.0, palette::INK_DEEP);
        let done = strip.width() * progress.clamp(0.0, 1.0);
        painter.rect_filled(
            strip.with_max_x(strip.left() + done),
            0.0,
            palette::GOLD_BRIGHT,
        );
    } else if !tile.enabled && tile.unaffordable() && tile.blocker.is_none() {
        // Short of resources, and nothing else in the way: red rising from
        // the bottom, as high as the share of the price missing (never
        // under `SHORT_COVER_LEAST`). A tile locked for another reason (a
        // later level, a later age) is only greyed: its price isn't why.
        let cover = cost::short_cover(&tile.price.unwrap_or_default(), &tile.short);
        let red = picture.with_min_y(picture.bottom() - picture.height() * cover);
        painter.rect_filled(red, 0.0, SHORT_RED);
    }
    if tile.signature {
        theme::paint_signature(painter, picture);
    }
    if let Some(count) = tile.badge.filter(|&n| n > 0) {
        let radius = (rect.width() * 0.11).clamp(8.0, 11.0);
        let center = rect.right_top() + vec2(-radius - 2.0, radius + 2.0);
        painter.circle(
            center,
            radius,
            palette::GOLD_DIM,
            Stroke::new(1.0_f32, palette::GOLD),
        );
        painter.text(
            center,
            Align2::CENTER_CENTER,
            count.to_string(),
            FontId::proportional(radius * 1.25),
            palette::INK_DEEP,
        );
    }
    // Pinned to the tracker: a small pennant in the top right corner.
    if tile.pin == Some(true) {
        let at = rect.right_top() + vec2(-11.0, 6.0);
        let stroke = Stroke::new(1.5_f32, palette::GOLD_BRIGHT);
        painter.line_segment([at, at + vec2(0.0, 12.0)], stroke);
        painter.add(egui::Shape::convex_polygon(
            vec![at, at + vec2(7.0, 2.5), at + vec2(0.0, 5.0)],
            palette::GOLD_BRIGHT,
            stroke,
        ));
    }
    if let Some(key) = &tile.hotkey {
        let side = (rect.width() * 0.19).clamp(12.0, 17.0);
        let font = FontId::monospace(side * 0.68);
        let name = painter.layout_no_wrap(key.clone(), font, palette::GOLD_BRIGHT);
        // Wider for a key with more than a letter to its name.
        let size = vec2(side.max(name.size().x + 5.0), side);
        let cap = Rect::from_min_size(rect.left_top() + vec2(3.0, 3.0), size);
        painter.rect_filled(cap, 2.0, Color32::from_black_alpha(190));
        let at = cap.center() - name.size() / 2.0;
        painter.galley(at, name, palette::GOLD_BRIGHT);
    }
    let (stroke, width) = if tile.selected {
        (palette::GOLD_BRIGHT, 2.0)
    } else if hovered {
        (palette::GOLD, 1.0)
    } else {
        (palette::GOLD_DIM.gamma_multiply(0.8), 1.0_f32)
    };
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(width, stroke),
        egui::StrokeKind::Inside,
    );
    if tile.glow {
        tutorial_glow(ui, rect);
    }
}

/// The check of what is done.
pub(super) fn tick(painter: &Painter, center: Pos2, scale: f32) {
    let at = |x, y| center + vec2(x, y) * scale;
    let pen = Stroke::new(1.8 * scale, palette::GOLD_BRIGHT);
    painter.line_segment([at(-4., 0.25), at(-1.2, 3.25)], pen);
    painter.line_segment([at(-1.2, 3.25), at(4., -3.25)], pen);
}

/// What a tile shows in place of a picture: an order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Mark {
    AttackMove,
    Patrol,
    Stop,
    Explore,
    Bell,
    /// Out through a doorway, and back in.
    LetOut,
    CallBack,
    Missile,
    /// An aircraft over a target, round a place it guards, and down to its
    /// strip.
    Raid,
    Cover,
    Home,
    /// A plot crossed out, and a row of them.
    Cancel,
    CancelAll,
}

impl Mark {
    fn paint(self, painter: &Painter, center: Pos2, radius: f32, usable: bool) {
        let ink = if usable {
            palette::GOLD_BRIGHT
        } else {
            palette::GOLD_DIM
        };
        let pen = Stroke::new((radius * 0.12).clamp(1.7, 3.0), ink);
        let at = |x, y| center + vec2(x, y) * radius;
        match self {
            Mark::Missile => {
                let body = [
                    (0., -1.),
                    (0.32, -0.44),
                    (0.32, 0.18),
                    (0.6, 0.64),
                    (0., 0.41),
                    (-0.6, 0.64),
                    (-0.32, 0.18),
                    (-0.32, -0.44),
                ];
                painter.add(egui::Shape::closed_line(
                    body.map(|(x, y)| at(x, y)).to_vec(),
                    pen,
                ));
                painter.line_segment([at(0., 0.62), at(0., 1.)], pen);
            }
            Mark::AttackMove => {
                for size in [0.4, 0.82] {
                    painter.circle_stroke(at(-0.16, 0.16), size * radius, pen);
                }
                painter.arrow(at(-0.16, 0.16), vec2(1.25, -1.25) * radius, pen);
            }
            Mark::Patrol => {
                for sign in [-1., 1.] {
                    painter.arrow(at(-sign, -sign * 0.4), vec2(2. * sign, 0.) * radius, pen);
                }
            }
            Mark::Stop => {
                painter.circle_stroke(center, radius, pen);
                let square = Rect::from_center_size(center, vec2(radius * 0.8, radius * 0.8));
                painter.rect_filled(square, 1., ink);
            }
            Mark::Explore => theme::paint_compass_rose(painter, center, radius * 1.15, 0.0),
            Mark::Bell => {
                painter.circle_stroke(at(0., -0.78), 0.14 * radius, pen);
                painter.add(egui::Shape::closed_line(
                    vec![
                        at(-0.82, 0.56),
                        at(-0.57, 0.26),
                        at(-0.49, -0.37),
                        at(-0.3, -0.6),
                        at(0., -0.7),
                        at(0.3, -0.6),
                        at(0.49, -0.37),
                        at(0.57, 0.26),
                        at(0.82, 0.56),
                    ],
                    pen,
                ));
                painter.circle_filled(at(0., 0.74), 0.16 * radius, ink);
            }
            Mark::LetOut | Mark::CallBack => {
                // A doorway open on the side the arrow passes through.
                let side = if self == Mark::LetOut { -1. } else { 1. };
                painter.add(egui::Shape::line(
                    vec![
                        at(0.1 * side, -0.95),
                        at(0.95 * side, -0.95),
                        at(0.95 * side, 0.95),
                        at(0.1 * side, 0.95),
                    ],
                    pen,
                ));
                let from = if self == Mark::LetOut { -0.35 } else { -1. };
                painter.arrow(at(from, 0.), vec2(1.35, 0.) * radius, pen);
            }
            Mark::Raid => {
                for size in [0.26, 0.52] {
                    painter.circle_stroke(at(0.55, 0.6), size * radius, pen);
                }
                plane(painter, at(-0.4, -0.45), radius * 0.72, vec2(0.7, 0.7), ink);
            }
            Mark::Cover => {
                painter.circle_stroke(at(0., 0.15), 0.85 * radius, pen);
                painter.circle_filled(at(0., 0.15), 0.16 * radius, ink);
                plane(painter, at(0., -0.7), radius * 0.6, vec2(1., 0.), ink);
            }
            Mark::Home => {
                painter.line_segment([at(-1., 0.9), at(1., 0.9)], pen);
                painter.line_segment([at(-0.55, 0.6), at(0.55, 0.6)], pen);
                plane(painter, at(0., -0.3), radius * 0.72, vec2(0.92, 0.39), ink);
            }
            Mark::Cancel | Mark::CancelAll => {
                // Plots as they lie on the map, one or three in a row.
                let plots: &[(f32, f32, f32)] = if self == Mark::Cancel {
                    &[(0., 0.25, 1.15)]
                } else {
                    &[(-0.8, 0.65, 0.55), (0., 0.25, 0.55), (0.8, -0.15, 0.55)]
                };
                for &(x, y, half) in plots {
                    let low = half * 0.5;
                    let corners = [(-half, 0.), (0., -low), (half, 0.), (0., low)];
                    let plot = corners.map(|(dx, dy)| at(x + dx, y + dy)).to_vec();
                    painter.add(egui::Shape::closed_line(plot, pen));
                }
                let cross =
                    Stroke::new(pen.width * 1.3, if usable { palette::DANGER } else { ink });
                let (x, y, arm) = (0., if self == Mark::Cancel { 0.25 } else { 0.05 }, 0.62);
                painter.line_segment([at(x - arm, y - arm), at(x + arm, y + arm)], cross);
                painter.line_segment([at(x + arm, y - arm), at(x - arm, y + arm)], cross);
            }
        }
    }
}

/// An aircraft from above, `size` from its middle to its nose, which points
/// along `ahead`.
fn plane(painter: &Painter, middle: Pos2, size: f32, ahead: Vec2, ink: Color32) {
    let side = ahead.rot90();
    let at = |x: f32, y: f32| middle + (ahead * x + side * y) * size;
    for part in [
        [
            at(1., 0.),
            at(0.6, 0.15),
            at(-0.95, 0.07),
            at(-0.95, -0.07),
            at(0.6, -0.15),
        ],
        [
            at(0.35, 0.),
            at(0.3, 1.),
            at(-0.05, 1.),
            at(-0.1, 0.),
            at(0.1, 0.),
        ],
        [
            at(0.35, 0.),
            at(0.3, -1.),
            at(-0.05, -1.),
            at(-0.1, 0.),
            at(0.1, 0.),
        ],
        [
            at(-0.65, 0.),
            at(-0.7, 0.38),
            at(-0.95, 0.38),
            at(-0.95, -0.38),
            at(-0.7, -0.38),
        ],
    ] {
        let part = egui::Shape::convex_polygon(part.to_vec(), ink, Stroke::NONE);
        painter.add(part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::ResourceBundle;

    fn tile(title: &str, price: ResourceBundle, subtitle: &str) -> Tile {
        Tile {
            title: title.to_owned(),
            subtitle: subtitle.to_owned(),
            price: Some(price),
            blocker: (!subtitle.is_empty()).then(|| subtitle.to_owned()),
            ..Default::default()
        }
    }

    fn with_painter(look: impl FnOnce(&Painter)) {
        let ctx = egui::Context::default();
        ctx.begin_pass(egui::RawInput::default());
        look(&ctx.layer_painter(egui::LayerId::background()));
        ctx.end_pass().drop_without_applying_deltas();
    }

    #[test]
    fn words_give_way_to_the_picture_in_small_tiles() {
        with_painter(|painter| {
            let farm = tile("Farm", ResourceBundle::new(0, 60, 0), "");
            let camp = tile("Lumber Camp", ResourceBundle::new(80, 0, 0), "");
            let tiles = [&farm, &camp];
            let plan = |w, h| Words::plan(painter, &tiles, vec2(w, h), false);
            // Room for the name and the price.
            let both = plan(86., 75.);
            assert!(matches!(both.tiles[0].under, Under::Price(_)));
            assert!(75. - both.height >= PICTURE_LEAST);
            // For the name alone, then for neither.
            let name = plan(60., 58.);
            assert!(matches!(name.tiles[1].under, Under::Nothing));
            assert!(name.height < both.height);
            assert_eq!(plan(46., 52.).height, 0.);
            assert_eq!(plan(86., 44.).height, 0.);
        });
    }

    #[test]
    fn every_word_fits_its_tile() {
        with_painter(|painter| {
            let dear = ResourceBundle::new(0, 250, 150).with_gold(50);
            for (width, height) in [(72., 82.), (86., 75.), (103., 90.), (130., 110.)] {
                let tiles = [
                    tile("Refinery", dear, ""),
                    tile("Siege Factory", dear, "Needs Merchant Guilds"),
                    tile("University", dear, "Needs the Enlightenment Age"),
                ];
                let tiles: Vec<_> = tiles.iter().collect();
                let words = Words::plan(painter, &tiles, vec2(width, height), false);
                assert_eq!(words.tiles.len(), tiles.len(), "{width}");
                for laid in &words.tiles {
                    let under = match &laid.under {
                        Under::Price(price) => price.width(),
                        Under::Words(words) => words.size().x,
                        Under::Nothing => panic!("nothing under the name at {width}"),
                    };
                    assert!(laid.name.size().x <= width && under <= width, "{width}");
                    assert!(laid.height() <= words.height);
                }
            }
        });
    }

    #[test]
    fn one_dear_tile_does_not_take_the_prices_off_the_others() {
        with_painter(|painter| {
            let cheap = tile("Farm", ResourceBundle::new(0, 60, 0), "");
            let dear = ResourceBundle::new(1000, 1000, 1000).with_gold(1000);
            let dear = tile("Refinery", dear, "");
            let words = Words::plan(painter, &[&cheap, &dear], vec2(86., 75.), false);
            assert!(matches!(words.tiles[0].under, Under::Price(_)));
            assert!(matches!(words.tiles[1].under, Under::Nothing));
        });
    }

    #[test]
    fn a_wonders_name_breaks_only_between_words() {
        let data = sim::GameData::embedded();
        with_painter(|painter| {
            let wonders = data.building_defs.buildings.iter();
            for wonder in wonders.filter(|def| def.is_wonder()) {
                let name = on_two_lines(painter, &wonder.name, 11., 58., palette::GOLD);
                assert!(!name.elided && name.rows.len() <= 2, "{}", wonder.name);
                let lines: Vec<String> = name.rows.iter().map(|row| row.text()).collect();
                assert_eq!(lines.join(" ").replace("  ", " "), wonder.name);
            }
        });
    }

    #[test]
    fn a_reason_loses_its_needs_before_it_is_cut_short() {
        with_painter(|painter| {
            let ink = palette::GOLD;
            let text = |room| {
                reason(painter, "Needs the Medieval Age", 10., room, ink)
                    .job
                    .text
                    .clone()
            };
            assert_eq!(text(400.), "Needs the Medieval Age");
            assert_eq!(text(80.), "Medieval Age");
            assert_eq!(text(50.), "Medieval");
        });
    }
}
