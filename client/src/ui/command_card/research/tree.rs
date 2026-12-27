//! All there is to research at a building, over the map: a row for each line
//! and a column for each age. It stands on the menu it was opened from, and
//! leaves the control groups' tabs between them free.

use bevy_egui::egui::{self, pos2, vec2, Color32, Pos2, Rect, Sense, Stroke, Ui};

use super::{on_two_lines, paint_edge, paint_step, press, Kind, Line, Shelf};
use crate::ui::command_card::{palette, roman, theme};
use crate::ui::hud_bar::BarLayout;

/// How many ages there are, each a column.
const AGES: usize = 8;
/// Between two pictures.
const GAP: f32 = 3.0;
/// From the tabs under it and the resources above it.
const CLEAR: f32 = 6.0;
const LARGEST: f32 = 72.0;
/// A picture smaller than this is only a smudge. Where all the rows don't
/// fit with larger ones they scroll, and the pictures are as large as the
/// tree is wide, up to [`SCROLLED`].
const SMALLEST: f32 = 38.0;
const SCROLLED: f32 = 50.0;
/// What the scroll bar takes.
const BAR: f32 = 12.0;

/// Where the parts of the tree go.
pub(super) struct Layout {
    pub panel: Rect,
    /// The rows of pictures, under the ages' numerals. All of them, or as
    /// much as there is room for.
    pub rows: Rect,
    /// How large a picture is.
    pub side: f32,
    /// How wide the lines' names are.
    names: f32,
    small: bool,
}

impl Layout {
    pub fn of(screen: Rect, hud: &BarLayout, lines: usize) -> Self {
        let lines = lines.max(1) as f32;
        let small = screen.height() < 600.0;
        let (margin, head, names) = if small {
            (8.0, 15.0, 62.0)
        } else {
            (12.0, 20.0, 88.0)
        };
        let menu = hud.commands;
        let bottom = hud.tabs.top() - CLEAR;
        let top = screen.top() + crate::ui::top_bar_depth(screen.width()) + CLEAR;
        let room = vec2(
            menu.width().max(480.0) - 2.0 * margin - names,
            bottom - top - 2.0 * margin - head,
        );
        let across = |room: f32| (room + GAP) / AGES as f32 - GAP;
        let down = (room.y + GAP) / lines - GAP;
        let whole = down >= SMALLEST.min(across(room.x));
        let (side, bar) = if whole {
            (down.min(across(room.x)).min(LARGEST), 0.0)
        } else {
            (across(room.x - BAR).min(SCROLLED), BAR)
        };
        let all = lines * (side + GAP) - GAP;
        // However low the window, there is a row to scroll.
        let height = if whole {
            all
        } else {
            room.y.min(all).max(side)
        };
        let grid = AGES as f32 * (side + GAP) - GAP;
        let size = vec2(names + grid + bar, head + height) + vec2(margin, margin) * 2.0;
        // As wide as the menu under it, if that is only a little wider.
        let spare = menu.width() - size.x;
        let width = size.x + if spare < 14.0 { spare.max(0.0) } else { 0.0 };
        let left = menu
            .left()
            .min(screen.right() - width - 8.0)
            .max(screen.left() + 8.0);
        let panel = Rect::from_min_size(pos2(left, bottom - size.y), vec2(width, size.y));
        Self {
            rows: Rect::from_min_max(
                panel.min + vec2(margin, margin + head),
                panel.max - vec2(margin, margin),
            ),
            panel,
            small,
            names,
            side,
        }
    }

    /// The place of a line's step in an age, from 1, with the first row at
    /// `top`.
    pub fn cell(&self, top: f32, row: usize, age: usize) -> Rect {
        let origin = pos2(self.rows.left() + self.names, top);
        let at = vec2((age - 1) as f32, row as f32) * (self.side + GAP);
        Rect::from_min_size(origin + at, vec2(self.side, self.side))
    }
}

/// The tree of `shelf`. Returns the step ordered.
pub(super) fn show(ctx: &egui::Context, hud: &BarLayout, shelf: &Shelf) -> Option<String> {
    let at = Layout::of(ctx.viewport_rect(), hud, shelf.lines.len());
    egui::Area::new(egui::Id::new("research_tree"))
        .order(egui::Order::Foreground)
        .fixed_pos(at.panel.min)
        .constrain(false)
        .show(ctx, |ui| {
            // The whole panel takes the pointer, or the map would.
            ui.allocate_exact_size(at.panel.size(), Sense::click());
            paint_panel(ui, &at, shelf);
            // A scroll bar that is there before the mouse moves.
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                foreground_color: true,
                ..egui::style::ScrollStyle::solid()
            };
            let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(at.rows));
            rows.set_clip_rect(at.rows.expand(1.0));
            egui::ScrollArea::vertical()
                .id_salt(("research_tree", shelf.building))
                .auto_shrink(false)
                .min_scrolled_height(0.0)
                .show(&mut rows, |ui| {
                    let height = shelf.lines.len() as f32 * (at.side + GAP) - GAP;
                    let size = vec2(ui.available_width(), height);
                    let (area, _) = ui.allocate_exact_size(size, Sense::hover());
                    let lines = shelf.lines.iter().enumerate();
                    lines.fold(None, |clicked, (row, line)| {
                        show_line(ui, &at, area.top(), row, line).or(clicked)
                    })
                })
                .inner
        })
        .inner
}

/// The ground, the ages' numerals, and the column of the player's age.
fn paint_panel(ui: &Ui, at: &Layout, shelf: &Shelf) {
    let painter = ui.painter();
    let rect = at.panel;
    painter.add(ui.visuals().window_shadow.as_shape(rect, 10));
    painter.rect(
        rect,
        10.0,
        // Nothing shows through: the map has names and prices of its own.
        Color32::from_rgb(10, 26, 40),
        Stroke::new(1.25, palette::GOLD),
        egui::StrokeKind::Inside,
    );
    painter.rect_stroke(
        rect.shrink(4.0),
        6.0,
        Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.55)),
        egui::StrokeKind::Inside,
    );
    let numerals = if at.small { 10.5 } else { 13.0 };
    for age in 1..=AGES {
        let column = at.cell(at.rows.top(), 0, age);
        let ink = if age == shelf.age {
            let head = 1.6 * numerals;
            let now = Rect::from_min_max(
                pos2(column.left(), at.rows.top() - head),
                pos2(column.right(), at.rows.bottom()),
            );
            painter.rect(
                now.expand(2.5),
                2.0,
                palette::GOLD.gamma_multiply(0.16),
                Stroke::new(1.0, palette::GOLD),
                egui::StrokeKind::Inside,
            );
            palette::GOLD_BRIGHT
        } else {
            palette::GOLD_DIM
        };
        let numeral = theme::display_galley(ui, &roman(age), numerals, 0.6, ink);
        let middle = column.center_top() - vec2(0.0, numerals * 0.72);
        painter.galley(middle - numeral.size() / 2.0, numeral, ink);
    }
}

/// A line's name and its pictures.
fn show_line(ui: &mut Ui, at: &Layout, top: f32, row: usize, line: &Line) -> Option<String> {
    let middle = at.cell(top, row, 1).center().y;
    let name = name_galley(ui, &line.name, at);
    let left = at.rows.left() + 2.0 - name.rect.left();
    let origin = Pos2::new(left, middle - name.size().y / 2.0);
    ui.painter().galley(origin, name, palette::GOLD);
    if matches!(line.kind, Kind::Projects { .. }) {
        // One wide tile per project, without a connecting line or an
        // order between them. Both picture and name accept the order.
        let mut clicked = None;
        for (index, step) in line.steps.iter().enumerate() {
            let picture = at.cell(top, row, index * 2 + 1);
            let words = at.cell(top, row, index * 2 + 2);
            let rect = picture.union(words);
            let (hovered, ordered) = press(ui, rect, step);
            let tile = &step.tile;
            ui.painter()
                .rect_filled(rect, 0., super::face(tile, hovered));
            paint_step(ui, picture, tile, hovered, true);
            let ink = super::ink(tile, hovered);
            let name = on_two_lines(ui.painter(), &tile.title, 12., words.width() - 2., ink);
            ui.painter()
                .galley(words.center() - name.rect.center().to_vec2(), name, ink);
            paint_edge(ui, rect, tile, hovered);
            if ordered {
                clicked = Some(step.id.clone());
            }
        }
        return clicked;
    }
    // Steps ages apart are still one line.
    if let (Some(first), Some(last)) = (line.steps.first(), line.steps.last()) {
        ui.painter().hline(
            at.cell(top, row, first.age).center().x..=at.cell(top, row, last.age).center().x,
            middle,
            Stroke::new(2.0, palette::GOLD_DIM.gamma_multiply(0.7)),
        );
    }
    let mut clicked = None;
    for step in &line.steps {
        let place = at.cell(top, row, step.age);
        let (hovered, ordered) = press(ui, place, step);
        paint_step(ui, place, &step.tile, hovered, true);
        if step.tile.glow {
            paint_edge(ui, place, &step.tile, hovered);
        }
        if ordered {
            clicked = Some(step.id.clone());
        }
    }
    clicked
}

/// A line's name before its row: smaller until it fits, or on two lines.
fn name_galley(ui: &Ui, name: &str, at: &Layout) -> std::sync::Arc<egui::Galley> {
    let room = at.names - 8.0;
    let (largest, least) = if at.small { (10.0, 7.5) } else { (13.0, 10.0) };
    let mut size = largest;
    loop {
        let galley = theme::display_galley(ui, name, size, 0.5, palette::GOLD);
        if galley.size().x <= room {
            return galley;
        }
        if size <= least {
            return theme::display_galley_wrap(ui, name, size, 0.3, palette::GOLD, room);
        }
        size -= 0.5;
    }
}
