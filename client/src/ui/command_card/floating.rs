//! Where the parts of the menu's cards go, and the parts they share: a row
//! of up to three tiles, the queue under them, and beside them a table,
//! research, rows that say what they do, or a few words.

use bevy_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Painter, Rect, Sense, Stroke, Ui,
};
use shared::{EntityId, QueueItem, PRODUCTION_QUEUE_SIZE};

use super::tile::{one_line, paint_state, Words};
use super::{
    heading_at, icon_tooltip, palette, refuse, research, theme, tooltip, Card, Tile, TileClick,
};
use crate::ui::hud_bar::{BarLayout, WELL_MARGIN};
use crate::ui::motion;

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
    let inner = whole.shrink2(WELL_MARGIN);
    let up_to = |edge: f32| Some(whole.with_max_x(edge + WELL_MARGIN.x));
    let research = |lines, notes| {
        let width = research::card_width(inner.width(), lines, notes);
        up_to(inner.left() + width)
    };
    match card {
        Card::Note { .. } => None,
        Card::Research { lines, notes, .. } => research(*lines, !notes.is_empty()),
        Card::Gate { .. } => research(1, true),
        Card::Orders { .. }
        | Card::Site(_)
        | Card::Garrison { .. }
        | Card::Train {
            upgrades: None,
            exchange: false,
            ..
        } => up_to(Places::of(inner, inner.width()).head.right()),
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
        // A tiny window has no room for a whole card. Keep the player able
        // to reach every tile and note.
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
    pub(super) under: Rect,
    /// Beside them, or below when the menu is too narrow for that.
    pub side_head: Rect,
    pub side: Rect,
    pub(super) stacked: bool,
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

fn tile_width(card: f32) -> f32 {
    (card + TILE_GAP) / COLUMNS as f32 - TILE_GAP
}

/// Up to three tiles in their places. Reports a click on one.
pub(super) fn tiles(ui: &mut Ui, places: &Places, tiles: &[&Tile]) -> Option<TileClick> {
    tile_row(ui, places, tiles, |_, _| None)
}

fn tile_row(
    ui: &mut Ui,
    places: &Places,
    tiles: &[&Tile],
    press: impl Fn(usize, &egui::Response) -> Option<f32>,
) -> Option<TileClick> {
    let words = Words::plan(ui.painter(), tiles, places.tile, false);
    let mut clicked = None;
    for (index, tile) in tiles.iter().enumerate() {
        let rect = places.tile(index);
        let response = ui.interact(rect, ui.id().with(("cell", index)), Sense::click());
        words.paint_tile(
            ui,
            index,
            rect,
            tile,
            response.hovered(),
            press(index, &response),
        );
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
    keyed: Option<usize>,
) -> (Option<usize>, Option<usize>) {
    let places = Places::of(ui.available_rect_before_wrap(), menu);
    heading_at(ui, places.head, "Orders");
    heading_at(ui, places.side_head, "Stance");
    let clicked = tile_row(ui, &places, &orders.each_ref(), |index, response| {
        order_press(response, keyed == Some(index))
    });
    let order = match clicked {
        Some(TileClick::Primary(index)) => Some(index),
        _ => None,
    };
    let note = "Right-click an enemy to attack it. On a plain move, soldiers walk past enemies.";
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

/// A fresh activation replaces the tile's press. Forget it as soon as
/// the army card disappears, even if another card uses the same cells.
fn order_press(response: &egui::Response, keyed: bool) -> Option<f32> {
    let ctx = &response.ctx;
    let id = response.id.with("army_press");
    let now = ctx.input(|input| input.time);
    let pass = ctx.cumulative_pass_nr();
    let enabled = motion::enabled(ctx) && response.enabled();
    let pressed = response.clicked() || keyed;
    let progress = ctx.data_mut(|data| {
        let (last, start) = if pressed {
            (pass, now)
        } else {
            data.get_temp::<(u64, f64)>(id)?
        };
        let t = ((now - start) / 0.140) as f32;
        if !enabled || t >= 1.0 || last + 1 < pass {
            data.remove::<(u64, f64)>(id);
            None
        } else {
            data.insert_temp(id, (pass, start));
            Some(t.max(0.0))
        }
    });
    if progress.is_some() {
        ctx.request_repaint();
    }
    progress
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
                        let line = if item.ticks_remaining == 0
                            && item.kind == shared::QueueKind::Unit(shared::UnitType::Caravan)
                        {
                            "Waiting for a free caravan place".to_owned()
                        } else {
                            format!("In progress  ·  {:.0}%", done * 100.0)
                        };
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
    // Only the shared stance from the current snapshot is underlined.
    let selected = tiles.iter().position(|tile| tile.selected);
    let (_, t) = motion::transition(ui.ctx(), ui.id().with("army_stance"), selected, 0.180);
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
        if tile.selected {
            let ease = 1.0 - (1.0 - t).powi(3);
            let width = (rect.width() - 4.0) * (0.12 + 0.88 * ease);
            let edge = Rect::from_center_size(rect.center_bottom() - vec2(0., 3.), vec2(width, 2.));
            ui.painter().rect_filled(
                edge,
                0.,
                palette::GOLD_BRIGHT.gamma_multiply(0.45 + 0.55 * ease),
            );
        }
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

/// A button's name, and under it what it does, as far as there is room.
fn paint_row(ui: &Ui, rect: Rect, tile: &Tile, hovered: bool) {
    let hovered = hovered && tile.enabled;
    let painter = ui.painter().with_clip_rect(rect);
    let fill = if tile.selected {
        palette::CARD_SELECTED
    } else if hovered {
        palette::BUTTON_HOVER
    } else {
        Color32::from_rgb(18, 38, 55)
    };
    painter.rect_filled(rect, 0.0, fill);
    let inner = rect.shrink2(vec2(9.0, 5.0));
    let ink = if tile.selected || hovered {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    // The one chosen has a diamond before its name.
    let left = inner.left() + if tile.selected { 15.0 } else { 0.0 };
    let room = inner.right() - left;
    let size = (rect.height() * 0.36).clamp(11.0, 14.5);
    let name = one_line(&painter, &tile.title, size, room, ink);
    let first = name.size().y;
    let lines = ((inner.height() - first) / (12.0 * 1.25)).floor() as usize;
    let about = (!tile.about.is_empty() && lines > 0).then(|| {
        let font = FontId::proportional(12.0);
        let ink = palette::PARCHMENT_DIM.lerp_to_gamma(palette::PARCHMENT, 0.45);
        theme::wrapped_galley(ui, &tile.about, font, ink, room, lines)
    });
    let under = about.as_ref().map_or(0.0, |about| about.size().y);
    let top = inner.center().y - (first + under) / 2.0;
    if tile.selected {
        let mark = pos2(inner.left() + 5.0, top + first / 2.0);
        theme::paint_diamond(&painter, mark, 4.5, ink);
    }
    painter.galley(pos2(left, top), name, ink);
    if let Some(about) = about {
        painter.galley(pos2(left, top + first), about, palette::PARCHMENT_DIM);
    }
    paint_state(ui, rect, rect.shrink(1.0), tile, hovered);
}

/// Fit the caption on a single line even when the user shrinks the panel.
pub(super) fn label(painter: &Painter, rect: Rect, text: &str, size: f32, ink: Color32) {
    let galley = one_line(painter, text, size, rect.width() - 4.0, ink);
    painter
        .with_clip_rect(rect)
        .galley(rect.center() - galley.size() * 0.5, galley, ink);
}
