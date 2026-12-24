//! Prices drawn as each resource's glyph (the ones in the resource panel)
//! followed by its amount: no words, so four resources fit in a cell.
//! Amounts the player is short of are drawn in red.

use std::sync::Arc;

use bevy_egui::egui;
use egui::{pos2, vec2, Align2, Color32, FontId, Galley, Painter, Pos2};
use shared::{ResourceBundle, ResourceType};

use super::theme::{self, palette};

/// Each resource in a price with its amount, in the resource panel's order.
pub fn parts(cost: &ResourceBundle) -> Vec<(ResourceType, u32)> {
    ResourceType::ALL
        .into_iter()
        .map(|resource| (resource, cost.get(resource)))
        .filter(|(_, amount)| *amount > 0)
        .collect()
}

/// How much more of each resource `cost` needs than `have` holds (zero
/// throughout when it can be paid).
pub fn shortfall(cost: &ResourceBundle, have: &ResourceBundle) -> ResourceBundle {
    let mut short = ResourceBundle::ZERO;
    for resource in ResourceType::ALL {
        short.set(
            resource,
            cost.get(resource).saturating_sub(have.get(resource)),
        );
    }
    short
}

/// The least share of a tile's height a shortfall covers in red, so a small
/// one still shows.
pub const SHORT_COVER_LEAST: f32 = 0.15;

/// How much of a tile's height, from the bottom, to cover in red for what is
/// still missing of its `price` (`short`, from [`shortfall`]): nothing when
/// it can be paid, else the share of the price missing (all resources
/// counted together), never under [`SHORT_COVER_LEAST`].
pub fn short_cover(price: &ResourceBundle, short: &ResourceBundle) -> f32 {
    let missing: u64 = ResourceType::ALL
        .into_iter()
        .map(|resource| u64::from(short.get(resource)))
        .sum();
    if missing == 0 {
        return 0.0;
    }
    let total: u64 = ResourceType::ALL
        .into_iter()
        .map(|resource| u64::from(price.get(resource)))
        .sum();
    let share = if total == 0 {
        1.0
    } else {
        (missing as f32 / total as f32).min(1.0)
    };
    share.max(SHORT_COVER_LEAST)
}

/// A glyph's width beside text of `size`: a little taller than the digits.
pub fn glyph(size: f32) -> f32 {
    size * 1.25
}

/// A price laid out at one text size, in one or two lines.
pub struct Fitted {
    lines: Vec<Vec<(ResourceType, Arc<Galley>)>>,
    size: f32,
    /// "Free", for a price of nothing.
    free: Option<Arc<Galley>>,
}

impl Fitted {
    fn line_width(&self, line: &[(ResourceType, Arc<Galley>)]) -> f32 {
        line_width(line, self.size)
    }

    fn line_height(&self) -> f32 {
        let text = self.lines.iter().flatten().map(|(_, g)| g.size().y);
        text.fold(glyph(self.size), f32::max)
    }

    /// How many lines it takes.
    pub fn lines(&self) -> usize {
        self.lines.len().max(1)
    }

    pub fn width(&self) -> f32 {
        match &self.free {
            Some(free) => free.size().x,
            None => self
                .lines
                .iter()
                .map(|line| self.line_width(line))
                .fold(0.0, f32::max),
        }
    }

    pub fn height(&self) -> f32 {
        match &self.free {
            Some(free) => free.size().y,
            None => self.line_height() * self.lines.len() as f32,
        }
    }

    /// Paint it with the middle of its top edge at `top`, each line centred.
    pub fn paint(&self, painter: &Painter, top: Pos2) {
        if let Some(free) = &self.free {
            painter.galley(
                pos2(top.x - free.size().x / 2.0, top.y),
                free.clone(),
                palette::PARCHMENT_DIM,
            );
            return;
        }
        let height = self.line_height();
        for (row, line) in self.lines.iter().enumerate() {
            let y = top.y + height * (row as f32 + 0.5);
            let left = top.x - self.line_width(line) / 2.0;
            paint_line(painter, pos2(left, y), line, self.size);
        }
    }
}

/// Lay `cost` out to fit `room` wide: on one line if it fits at any size
/// from `largest` down to `smallest`, else on two. Amounts in `short` are
/// red; the rest are `colour`.
pub fn fit(
    painter: &Painter,
    cost: &ResourceBundle,
    colour: Color32,
    short: &ResourceBundle,
    room: f32,
    largest: f32,
    smallest: f32,
) -> Fitted {
    fit_signed(
        painter,
        "",
        cost,
        (colour, short),
        room,
        (largest, smallest),
    )
}

/// What comes back to the player, laid out like a price ([`fit`]): each
/// amount with a plus before it.
pub fn fit_refund(
    painter: &Painter,
    refund: &ResourceBundle,
    room: f32,
    largest: f32,
    smallest: f32,
) -> Fitted {
    let ink = (palette::BONUS, &ResourceBundle::ZERO);
    fit_signed(painter, "+", refund, ink, room, (largest, smallest))
}

fn fit_signed(
    painter: &Painter,
    sign: &str,
    cost: &ResourceBundle,
    (colour, short): (Color32, &ResourceBundle),
    room: f32,
    (largest, smallest): (f32, f32),
) -> Fitted {
    let parts = parts(cost);
    if parts.is_empty() {
        let free = painter.layout_no_wrap(
            "Free".to_owned(),
            FontId::proportional(largest),
            palette::PARCHMENT_DIM,
        );
        return Fitted {
            lines: Vec::new(),
            size: largest,
            free: Some(free),
        };
    }
    let at = |size: f32, split: usize| {
        let items = amounts(painter, sign, &parts, size, colour, short);
        let mut lines = vec![items];
        if split < parts.len() {
            let rest = lines[0].split_off(split);
            lines.push(rest);
        }
        Fitted {
            lines,
            size,
            free: None,
        }
    };
    let sizes = || {
        let steps = ((largest - smallest) / 0.5).round().max(0.0) as usize;
        (0..=steps).map(move |step| largest - step as f32 * 0.5)
    };
    // One line, as large as fits; then two, the first line the longer, in
    // smaller type so both lines fit under a title.
    for size in sizes() {
        let fitted = at(size, parts.len());
        if fitted.width() <= room {
            return fitted;
        }
    }
    let wrapped = largest.min(smallest + 1.5);
    for size in sizes().filter(|size| *size <= wrapped) {
        let fitted = at(size, parts.len().div_ceil(2));
        if fitted.width() <= room {
            return fitted;
        }
    }
    at(smallest, parts.len().div_ceil(2))
}

/// One line at `size`, for a tooltip or a panel: allocates its room and
/// paints it.
pub fn line(
    ui: &mut egui::Ui,
    cost: &ResourceBundle,
    size: f32,
    colour: Color32,
    short: &ResourceBundle,
) -> egui::Response {
    let fitted = fit(ui.painter(), cost, colour, short, f32::INFINITY, size, size);
    let (rect, response) =
        ui.allocate_exact_size(vec2(fitted.width(), fitted.height()), egui::Sense::hover());
    fitted.paint(ui.painter(), rect.center_top());
    response
}

/// Rich tooltips have room to wrap. Keep each resource and its amount
/// together, even when a late-game price needs a second row.
pub(super) fn row(
    ui: &mut egui::Ui,
    label: &str,
    cost: &ResourceBundle,
    colour: Color32,
    short: &ResourceBundle,
) {
    const SIZE: f32 = 14.;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(9., 2.);
        ui.label(egui::RichText::new(label).size(SIZE).color(colour));
        let ink = palette::PARCHMENT;
        let amounts = amounts(ui.painter(), "", &parts(cost), SIZE, ink, short);
        if amounts.is_empty() {
            ui.label(
                egui::RichText::new("Free")
                    .size(SIZE)
                    .color(palette::PARCHMENT),
            );
        }
        for item in &amounts {
            let part = std::slice::from_ref(item);
            let size = vec2(line_width(part, SIZE), glyph(SIZE).max(item.1.size().y));
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            paint_line(ui.painter(), rect.left_center(), part, SIZE);
        }
    });
}

fn amounts(
    painter: &Painter,
    sign: &str,
    parts: &[(ResourceType, u32)],
    size: f32,
    colour: Color32,
    short: &ResourceBundle,
) -> Vec<(ResourceType, Arc<Galley>)> {
    parts
        .iter()
        .map(|&(resource, amount)| {
            let colour = if short.get(resource) > 0 {
                palette::DANGER
            } else {
                colour
            };
            let font = FontId::proportional(size);
            let text = painter.layout_no_wrap(format!("{sign}{amount}"), font, colour);
            (resource, text)
        })
        .collect()
}

/// Space between a glyph and its amount, and between one amount and the
/// next glyph.
fn gaps(size: f32) -> (f32, f32) {
    (size * 0.15, size * 0.6)
}

fn line_width(line: &[(ResourceType, Arc<Galley>)], size: f32) -> f32 {
    let (inner, between) = gaps(size);
    let parts: f32 = line
        .iter()
        .map(|(_, text)| glyph(size) + inner + text.size().x)
        .sum();
    parts + between * line.len().saturating_sub(1) as f32
}

/// Paint a line of glyphs and amounts from `left` (its left end, at the
/// height of its middle).
fn paint_line(painter: &Painter, left: Pos2, line: &[(ResourceType, Arc<Galley>)], size: f32) {
    let (inner, between) = gaps(size);
    let scale = glyph(size) / theme::RESOURCE_GLYPH;
    let mut x = left.x;
    for (resource, text) in line {
        theme::paint_resource_glyph_scaled(
            painter,
            pos2(x + glyph(size) / 2.0, left.y),
            *resource,
            scale,
        );
        x += glyph(size) + inner;
        let at = Align2::LEFT_CENTER.anchor_size(pos2(x, left.y), text.size());
        painter.galley(at.min, text.clone(), palette::PARCHMENT);
        x += text.size().x + between;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn red_covers_as_much_of_a_tile_as_its_price_is_missing() {
        let price = ResourceBundle::new(100, 100, 0);
        let cover = |have: ResourceBundle| short_cover(&price, &shortfall(&price, &have));
        // Paid for: no red.
        assert_eq!(cover(ResourceBundle::new(100, 150, 0)), 0.0);
        // One short of 200: still the least cover.
        assert_eq!(cover(ResourceBundle::new(99, 100, 0)), SHORT_COVER_LEAST);
        // Half missing covers half; all of it, the whole tile.
        assert_eq!(cover(ResourceBundle::new(0, 100, 0)), 0.5);
        assert_eq!(cover(ResourceBundle::ZERO), 1.0);
    }

    #[test]
    fn prices_skip_what_they_dont_ask_for() {
        assert_eq!(
            parts(&ResourceBundle::new(300, 0, 150).with_knowledge(50)),
            [
                (ResourceType::Food, 300),
                (ResourceType::Stone, 150),
                (ResourceType::Knowledge, 50),
            ]
        );
        assert!(parts(&ResourceBundle::ZERO).is_empty());
    }

    #[test]
    fn shortfalls_count_each_resource_short() {
        let have = ResourceBundle::new(500, 5, 500);
        let cost = ResourceBundle::new(100, 20, 0).with_knowledge(50);
        assert_eq!(
            parts(&shortfall(&cost, &have)),
            [(ResourceType::Wood, 15), (ResourceType::Knowledge, 50)]
        );
        assert_eq!(
            shortfall(&ResourceBundle::new(100, 0, 0), &have),
            ResourceBundle::ZERO
        );
    }
}
