//! Where the parts of the menu's cards go, and the parts they share: a row
//! of up to three tiles, the queue under them, and beside them a table, rows
//! that say what they do, or a few words.

use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, Ui,
};
use shared::{EntityId, QueueItem, PRODUCTION_QUEUE_SIZE};

use super::tile::{one_line, paint_state, tick, Words};
use super::{
    cost, heading_at, icon_tooltip, palette, refuse, theme, tooltip, Card, Tile, TileClick,
};
use crate::ui::hud_bar::{BarLayout, WELL_MARGIN};

/// The menu is divided in as many columns as the civilian buildings need,
/// and every card's tiles are as wide as one.
pub(super) const COLUMNS: usize = 7;
pub(super) const TILE_GAP: f32 = 4.0;
/// The most tiles a building, a scout or an army has: every card keeps their
/// places, so what stands beside them starts at the same line.
pub(super) const PLACES: usize = 3;
/// The narrowest tile, in a window with less than a seventh for each.
const TILE_LEAST: f32 = 40.0;
/// Between a card's heading and its first row, and before what stands
/// beside the tiles.
pub(super) const HEAD_GAP: f32 = 6.0;
const SIDE_GAP: f32 = 14.0;
/// Under the tiles: the queue and two lines of words.
const UNDER_TILES: f32 = 59.0;
const QUEUE_HEIGHT: f32 = 17.0;

/// The least room beside the tiles. With less, what belongs there goes
/// under them.
const SIDE_LEAST: f32 = 140.0;

/// The menu's place for `card`: as much of it, from the left, as the card
/// fills. None for one with nothing to press, whose words are in the
/// selection's box. The Classic bar has its section either way.
pub(super) fn well(hud: &BarLayout, card: &Card) -> Option<Rect> {
    let whole = hud.commands;
    if hud.map_slot.is_some() {
        return Some(whole);
    }
    match card {
        Card::Note { .. } => None,
        Card::Orders { .. }
        | Card::Garrison { .. }
        | Card::Train {
            upgrades: None,
            exchange: false,
            ..
        } => {
            let inner = whole.shrink2(WELL_MARGIN);
            let edge = Places::of(inner, inner.width()).head.right();
            Some(whole.with_max_x(edge + WELL_MARGIN.x))
        }
        _ => Some(whole),
    }
}

pub(super) fn show_card(
    ctx: &egui::Context,
    well: Rect,
    mode: crate::settings::HudLayout,
    card: &Card,
    selected: Option<EntityId>,
    contents: impl FnOnce(&mut Ui, f32),
) {
    super::super::hud_bar::show_panel(ctx, "command_card", well, mode, |ui, _| {
        if matches!(card, Card::Build) {
            // The grid always fits the well, even at the smallest panel size.
            contents(ui, ui.available_width());
            return;
        }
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

/// How tall the first line of a card is: the building tabs, or a heading.
pub(super) fn head_height(card: f32) -> f32 {
    (card * 0.14).clamp(20.0, 26.0)
}

/// Where the parts of a card with tiles go. The first tile has the first
/// building's place on every one of them.
pub(super) struct Places {
    /// Over the tiles.
    pub head: Rect,
    tile: egui::Vec2,
    /// Under the tiles and as wide as all three.
    under: Rect,
    /// Beside them, or below when the menu is too narrow for that.
    pub side_head: Rect,
    pub side: Rect,
    stacked: bool,
}

impl Places {
    /// In a `card` that may fill only part of a menu this wide.
    pub fn of(card: Rect, menu: f32) -> Self {
        let head = card.with_max_y(card.top() + head_height(card.height()));
        let body = card.with_min_y(head.bottom() + HEAD_GAP);
        let width = tile_width(menu).max(TILE_LEAST);
        let tiles = PLACES as f32 * (width + TILE_GAP) - TILE_GAP;
        if menu - tiles - SIDE_GAP < SIDE_LEAST {
            return Self::stacked(card, head, body);
        }
        let height = (body.height() - UNDER_TILES)
            .clamp(width * 0.85, width * 1.25)
            .min(body.height());
        let edge = card.left() + tiles;
        let side = (edge + SIDE_GAP).min(card.right());
        Self {
            stacked: false,
            head: head.with_max_x(edge),
            tile: vec2(width, height),
            under: Rect::from_min_max(
                pos2(card.left(), body.top() + height + HEAD_GAP),
                pos2(edge, body.bottom()),
            ),
            side_head: head.with_min_x(side),
            side: body.with_min_x(side),
        }
    }

    /// The tiles share the width of the card, and have half its height.
    fn stacked(card: Rect, head: Rect, body: Rect) -> Self {
        let width = (card.width() + TILE_GAP) / PLACES as f32 - TILE_GAP;
        let height = (body.height() * 0.5).min(width * 1.25);
        let under = body.with_min_y(body.top() + height + TILE_GAP);
        Self {
            head,
            tile: vec2(width, height),
            under,
            side_head: Rect::NOTHING,
            side: under.with_min_y(under.top() + QUEUE_HEIGHT + TILE_GAP),
            stacked: true,
        }
    }

    pub fn tile(&self, index: usize) -> Rect {
        let at = vec2(index as f32 * (self.tile.x + TILE_GAP), 0.0);
        let first = pos2(self.head.left(), self.head.bottom() + HEAD_GAP);
        Rect::from_min_size(first + at, self.tile)
    }

    pub fn queue(&self) -> Rect {
        self.under.with_max_y(self.under.top() + QUEUE_HEIGHT)
    }

    /// For a few words: the places left free by a building with fewer than
    /// three tiles, or the room under them and the queue, whichever holds
    /// more.
    pub fn note(&self, tiles: usize, queue: bool) -> Rect {
        let under = if self.stacked {
            Rect::NOTHING
        } else if queue {
            self.under.with_min_y(self.queue().bottom() + 5.0)
        } else {
            self.under
        };
        if tiles >= PLACES {
            return under;
        }
        let free = self.tile(tiles).union(self.tile(PLACES - 1));
        let free = free.with_min_x(free.left() + 5.0);
        if self.stacked || free.area() >= under.area() {
            free
        } else {
            under
        }
    }
}

/// The foot of a card without tiles, for a line or two about it all.
pub(super) fn foot_of(body: Rect) -> Rect {
    body.with_min_y(body.bottom() - (body.height() * 0.2).clamp(15.0, 31.0))
}

fn tile_width(card: f32) -> f32 {
    (card + TILE_GAP) / COLUMNS as f32 - TILE_GAP
}

/// Up to three tiles in their places. Reports a click on one.
pub(super) fn tiles(ui: &mut Ui, places: &Places, tiles: &[&Tile]) -> Option<TileClick> {
    let words = Words::plan(ui.painter(), tiles, places.tile, false);
    let mut clicked = None;
    for (index, tile) in tiles.iter().enumerate() {
        let rect = places.tile(index);
        let response = ui.interact(rect, ui.id().with(("cell", index)), Sense::click());
        words.paint_tile(ui, index, rect, tile, response.hovered());
        if response.clicked() && tile.enabled {
            clicked = Some(TileClick::Primary(index));
        } else if response.clicked() && !tile.done {
            refuse(ui.ctx());
        } else if response.secondary_clicked() {
            clicked = Some(TileClick::Secondary(index));
        }
        let response = response.on_hover_ui(|ui| icon_tooltip(ui, tile));
        if tile.enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// The army's card: its orders in the tiles' places, and beside them what
/// each stance has soldiers do. Returns the order and the stance clicked.
pub(super) fn army(
    ui: &mut Ui,
    menu: f32,
    orders: &[Tile; 3],
    stances: &[Tile; 3],
) -> (Option<usize>, Option<usize>) {
    let places = Places::of(ui.available_rect_before_wrap(), menu);
    heading_at(ui, places.head, "Orders");
    heading_at(ui, places.side_head, "Stance");
    let order = match tiles(ui, &places, &orders.each_ref()) {
        Some(TileClick::Primary(index)) => Some(index),
        _ => None,
    };
    let note = "Right click an enemy to attack it. On a plain move, soldiers walk past enemies.";
    words(
        ui,
        places.note(PLACES, false),
        note,
        12.0,
        palette::PARCHMENT_DIM,
    );
    // Below the tiles there is one line for all three.
    let (area, columns) = if places.stacked {
        (places.under, PLACES)
    } else {
        (places.side, 1)
    };
    (order, rows(ui, area, stances, columns))
}

/// A slot for each thing a building can have waiting, the first of them
/// filling as it gets done. Returns the slot right-clicked, to take what is
/// in it back.
pub(super) fn queue(
    ui: &mut Ui,
    strip: Rect,
    items: &[QueueItem],
    name: impl Fn(&shared::QueueKind) -> String,
) -> Option<usize> {
    let painter = ui.painter().clone();
    let number = painter.text(
        strip.right_center(),
        Align2::RIGHT_CENTER,
        format!("{} / {PRODUCTION_QUEUE_SIZE}", items.len()),
        FontId::proportional(12.5),
        if items.is_empty() {
            palette::PARCHMENT_DIM
        } else {
            palette::PARCHMENT
        },
    );
    let step = (number.left() - strip.left() - 5.0) / PRODUCTION_QUEUE_SIZE as f32;
    let mut taken_back = None;
    for index in 0..PRODUCTION_QUEUE_SIZE {
        let slot = Rect::from_min_size(
            strip.min + vec2(step * index as f32, 0.0),
            vec2(step - 3.0, strip.height()),
        );
        painter.rect_filled(slot, 1.0, palette::INK_DEEP);
        if let Some(item) = items.get(index) {
            let done = if index == 0 {
                1.0 - item.ticks_remaining as f32 / item.total_ticks.max(1) as f32
            } else {
                0.0
            };
            painter.rect_filled(slot, 1.0, palette::GOLD_DIM.gamma_multiply(0.75));
            painter.rect_filled(
                slot.with_max_x(slot.left() + slot.width() * done.clamp(0.0, 1.0)),
                1.0,
                palette::GOLD_BRIGHT,
            );
            let response = ui
                .interact(slot, ui.id().with(("queue", index)), Sense::click())
                .on_hover_ui(|ui| {
                    tooltip::heading(ui, &name(&item.kind), None);
                    if index == 0 {
                        let line = format!("In progress  ·  {:.0}%", done * 100.0);
                        tooltip::line(ui, &line, palette::PARCHMENT);
                    }
                    let undo = "Right-click to cancel it for a full refund.";
                    tooltip::line(ui, undo, palette::GOLD_BRIGHT);
                });
            if response.secondary_clicked() {
                taken_back = Some(index);
            }
        }
        painter.rect_stroke(
            slot,
            1.0,
            Stroke::new(1.0, palette::GOLD_DIM),
            egui::StrokeKind::Inside,
        );
    }
    taken_back
}

/// A few words in `rect`: as many lines as fit, and in a tooltip whatever
/// doesn't.
pub(super) fn words(ui: &mut Ui, rect: Rect, text: &str, size: f32, ink: Color32) -> f32 {
    let line = size * 1.25;
    let lines = (rect.height() / line).floor() as usize;
    if lines == 0 || rect.width() < 30.0 {
        return 0.0;
    }
    let font = FontId::proportional(size);
    let galley = theme::wrapped_galley(ui, text, font, ink, rect.width(), lines);
    if galley.elided {
        ui.interact(rect, ui.id().with(("words", text)), Sense::hover())
            .on_hover_text(text);
    }
    let height = galley.size().y;
    ui.painter().galley(rect.min, galley, ink);
    height
}

/// Buttons that say what they do, one under the other in `area` (or in
/// `columns`, side by side). Returns the one clicked.
pub(super) fn rows(ui: &mut Ui, area: Rect, tiles: &[Tile], columns: usize) -> Option<usize> {
    const GAP: f32 = 5.0;
    const TALLEST: f32 = 64.0;
    let down = tiles.len().div_ceil(columns).max(1) as f32;
    let height = ((area.height() + GAP) / down - GAP).min(TALLEST);
    let width = (area.width() + GAP) / columns as f32 - GAP;
    let mut clicked = None;
    for (index, tile) in tiles.iter().enumerate() {
        let place = vec2((index % columns) as f32, (index / columns) as f32);
        let rect = Rect::from_min_size(
            area.min + place * vec2(width + GAP, height + GAP),
            vec2(width, height),
        );
        let response = ui.interact(rect, ui.id().with(("row", index)), Sense::click());
        paint_row(ui, rect, tile, response.hovered());
        if response.clicked() && tile.enabled {
            clicked = Some(index);
        } else if response.clicked() && !tile.done {
            refuse(ui.ctx());
        }
        let response = response.on_hover_ui(|ui| icon_tooltip(ui, tile));
        if tile.enabled {
            response.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// A button's name, across from it the price or why it can't be used, and
/// under them what it does, as far as there is room.
fn paint_row(ui: &Ui, rect: Rect, tile: &Tile, hovered: bool) {
    let hovered = hovered && tile.enabled;
    let usable = tile.enabled || tile.selected || tile.done;
    let painter = ui.painter().with_clip_rect(rect);
    let fill = if tile.selected {
        palette::CARD_SELECTED
    } else if hovered {
        palette::BUTTON_HOVER
    } else if usable {
        Color32::from_rgb(18, 38, 55)
    } else {
        palette::PLAQUE
    };
    painter.rect_filled(rect, 0.0, fill);
    let inner = rect.shrink2(vec2(9.0, 5.0));
    let ink = if tile.selected || hovered || tile.done {
        palette::GOLD_BRIGHT
    } else if usable {
        palette::PARCHMENT
    } else {
        Color32::from_rgb(178, 170, 148)
    };
    // The one chosen has a diamond before its name, one bought a tick.
    let marked = tile.selected || tile.done;
    let left = inner.left() + if marked { 15.0 } else { 0.0 };
    let size = (rect.height() * 0.36).clamp(11.0, 14.5);
    let name = one_line(&painter, &tile.title, size, inner.right() - left, ink);
    // Across from the name if they fit beside each other, or else under it.
    let mut foot = foot(&painter, tile, inner.right() - left);
    let mut foot_size = foot.as_ref().map_or(egui::Vec2::ZERO, Foot::size);
    let beside = left + name.size().x + 14.0 + foot_size.x <= inner.right();
    if !beside && name.size().y + foot_size.y > inner.height() {
        // No room for both: the tooltip has the price.
        (foot, foot_size) = (None, egui::Vec2::ZERO);
    }
    let about = if beside || foot.is_none() {
        tile.about.as_str()
    } else {
        ""
    };
    let line = 12.0 * 1.25;
    let first = name.size().y.max(if beside { foot_size.y } else { 0.0 });
    let lines = ((inner.height() - first) / line).floor() as usize;
    let about = (!about.is_empty() && lines > 0).then(|| {
        let font = FontId::proportional(12.0);
        let ink = if usable {
            palette::PARCHMENT_DIM.lerp_to_gamma(palette::PARCHMENT, 0.45)
        } else {
            palette::PARCHMENT_DIM
        };
        theme::wrapped_galley(ui, about, font, ink, inner.right() - left, lines)
    });
    let under = if beside {
        about.as_ref().map_or(0.0, |about| about.size().y)
    } else {
        foot_size.y
    };
    let top = inner.center().y - (first + under) / 2.0;
    let middle = top + first / 2.0;
    let mark = pos2(inner.left() + 5.0, middle);
    if tile.done {
        tick(&painter, mark, 1.0);
    } else if tile.selected {
        theme::paint_diamond(&painter, mark, 4.5, ink);
    }
    let name_y = middle - name.size().y / 2.0;
    painter.galley(pos2(left, name_y), name, ink);
    if let Some(foot) = foot {
        let at = if beside {
            pos2(inner.right() - foot_size.x, middle - foot_size.y / 2.0)
        } else {
            pos2(left, top + first)
        };
        foot.paint(&painter, at);
    }
    if let Some(about) = about {
        painter.galley(pos2(left, top + first), about, palette::PARCHMENT_DIM);
    }
    let state = Tile {
        done: false,
        ..tile.clone()
    };
    paint_state(ui, rect, rect.shrink(1.0), &state, hovered);
}

/// What stands across from a row's name.
enum Foot {
    Price(cost::Fitted),
    Words(std::sync::Arc<egui::Galley>),
}

fn foot(painter: &Painter, tile: &Tile, room: f32) -> Option<Foot> {
    if !tile.subtitle.is_empty() {
        let ink = if tile.done {
            palette::BONUS
        } else {
            palette::GOLD
        };
        let words = one_line(painter, &tile.subtitle, 12.0, room, ink);
        return Some(Foot::Words(words));
    }
    let price = tile.price?;
    let ink = palette::PARCHMENT;
    Some(Foot::Price(cost::fit(
        painter,
        &price,
        ink,
        &tile.short,
        room,
        12.5,
        8.5,
    )))
}

impl Foot {
    fn size(&self) -> egui::Vec2 {
        match self {
            Foot::Price(price) => vec2(price.width(), price.height()),
            Foot::Words(words) => words.size(),
        }
    }

    fn paint(self, painter: &Painter, at: egui::Pos2) {
        match self {
            Foot::Price(price) => price.paint(painter, at + vec2(price.width() / 2.0, 0.0)),
            Foot::Words(words) => {
                painter.galley(at, words, palette::PARCHMENT);
            }
        }
    }
}

/// Fit the caption on a single line even when the user shrinks the panel.
pub(super) fn label(painter: &Painter, rect: Rect, text: &str, size: f32, ink: Color32) {
    let galley = one_line(painter, text, size, rect.width() - 4.0, ink);
    painter
        .with_clip_rect(rect)
        .galley(rect.center() - galley.size() * 0.5, galley, ink);
}
