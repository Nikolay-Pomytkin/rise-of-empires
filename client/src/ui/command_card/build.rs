//! The citizen's compact grid and expanded catalog share the same entries,
//! active tab and path into placement. Neither view issues a sim command.

use bevy_egui::egui::{self, pos2, vec2, Color32, FontId, Rect, Sense, Stroke, Ui};
use shared::{BuildingCategory, BuildingType};

use super::floating::{self, COLUMNS, HEAD_GAP, TILE_GAP};
use super::tile::Words;
use super::{cost, icon_tooltip, palette, refuse, theme, tooltip, tutorial_glow, Tile};
use crate::input::{BuildingPlacementState, InputState};
use crate::ui::{BarLayout, Pin, Pins};

pub(super) struct Entry {
    pub kind: BuildingType,
    pub footprint: u32,
    pub tile: Tile,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    Tab(BuildingCategory),
    Inspect(BuildingType),
    Collapse,
    Place(BuildingType),
    Pin(BuildingType),
}

impl Action {
    pub(super) fn apply(
        self,
        state: &mut BuildingPlacementState,
        pins: &mut Pins,
        input: &mut InputState,
    ) {
        match self {
            Self::Tab(tab) => {
                if state.category != tab {
                    state.category = tab;
                    state.placing = None;
                }
            }
            Self::Inspect(kind) => {
                state.catalog_focus = Some(kind);
                state.placing = None;
                input.armed = None;
            }
            Self::Collapse => state.catalog_focus = None,
            Self::Place(kind) => {
                state.catalog_focus = None;
                state.placing = (state.placing != Some(kind)).then_some(kind);
                input.armed = None;
            }
            Self::Pin(kind) => pins.toggle(Pin::Building(kind)),
        }
    }
}

pub(super) fn show(
    ui: &mut Ui,
    hud: &BarLayout,
    state: &BuildingPlacementState,
    entries: &[Entry],
    wanted: Option<BuildingCategory>,
) -> Option<Action> {
    let first = entries.first()?;
    let category = state.category;
    let open = state.catalog_focus.is_some();
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    let (header, body) = header_and_body(rect);
    let control = if open {
        Control::Collapse
    } else {
        Control::Expand(state.placing.unwrap_or(first.kind))
    };
    let mut action = tabs(ui, header, category, wanted, control);
    let size = grid_cell(body, category, entries.len(), 0).size();
    let tiles: Vec<&Tile> = entries.iter().map(|entry| &entry.tile).collect();
    let words = Words::plan(
        ui.painter(),
        &tiles,
        size,
        category == BuildingCategory::Wonder,
    );
    for (i, entry) in entries.iter().enumerate() {
        let cell = grid_cell(body, category, entries.len(), i);
        let response = ui.interact(cell, ui.id().with(("building", entry.kind)), Sense::click());
        words.paint_tile(ui, i, cell, &entry.tile, response.hovered(), None);
        if cell.width() >= 28.
            && entry.tile.pin != Some(true)
            && (entry.tile.blocker.is_some() || entry.tile.pin.is_some())
        {
            lock(ui.painter(), cell);
        }
        action = click(&response, entry).or(action);
        if open && response.hovered() && state.catalog_focus != Some(entry.kind) {
            action = action.or(Some(Action::Inspect(entry.kind)));
        } else if !open {
            response.on_hover_ui(|ui| icon_tooltip(ui, &entry.tile));
        }
    }
    if let Some(kind) = state.catalog_focus.filter(|_| ui.is_enabled()) {
        // The first frame after switching tabs still names the old selection.
        let inspected = entries.iter().find(|e| e.kind == kind).unwrap_or(first);
        let panel = catalog_rect(ui.ctx().viewport_rect(), hud, category);
        let result = egui::Area::new(egui::Id::new("build_catalog"))
            .order(egui::Order::Foreground)
            .fixed_pos(panel.min)
            .constrain(false)
            .show(ui.ctx(), |ui| {
                let (rect, _) = ui.allocate_exact_size(panel.size(), Sense::click());
                catalog(ui, rect, category, wanted, entries, inspected)
            });
        action = action
            .or(result.inner)
            .or_else(|| (inspected.kind != kind).then_some(Action::Inspect(inspected.kind)));
    }
    action
}

fn lock(p: &egui::Painter, cell: Rect) {
    let k = (cell.width() / 62.).clamp(1., 1.4);
    let c = cell.right_top() + vec2(-8., 8.) * k;
    p.circle_filled(c, 7. * k, palette::INK_DEEP);
    p.circle_stroke(
        c - vec2(0., 1.8 * k),
        2.3 * k,
        Stroke::new(1.25 * k, palette::GOLD),
    );
    p.rect_filled(
        Rect::from_center_size(c + vec2(0., 1.8 * k), vec2(7., 5.) * k),
        1.,
        palette::GOLD,
    );
}

fn click(response: &egui::Response, entry: &Entry) -> Option<Action> {
    if response.secondary_clicked() && entry.tile.pin.is_some() {
        Some(Action::Pin(entry.kind))
    } else if response.clicked() && entry.tile.enabled {
        Some(Action::Place(entry.kind))
    } else {
        if response.clicked() {
            refuse(&response.ctx);
        }
        if entry.tile.enabled || entry.tile.pin.is_some() {
            response
                .clone()
                .on_hover_cursor(egui::CursorIcon::PointingHand);
        }
        None
    }
}

/// The tabs, and the grid under them.
fn header_and_body(rect: Rect) -> (Rect, Rect) {
    let header = rect.with_max_y(rect.top() + floating::head_height(rect.height()));
    (header, rect.with_min_y(header.bottom() + HEAD_GAP))
}

/// Keep every slot fixed even as buildings become available. Military has
/// one row, Civilian and Wonders two. The first slot is where every card
/// has its first tile, and a short last row is left aligned.
fn grid_cell(body: Rect, category: BuildingCategory, count: usize, index: usize) -> Rect {
    let (rows, least) = match category {
        BuildingCategory::Civilian => (2, COLUMNS),
        BuildingCategory::Military => (1, 1),
        BuildingCategory::Wonder => (2, 1),
    };
    let cols = count.div_ceil(rows).max(least);
    let step = |room: f32, cells: usize| (room + TILE_GAP) / cells as f32;
    let step = vec2(step(body.width(), cols), step(body.height(), rows));
    let width = step.x - TILE_GAP;
    let height = (step.y - TILE_GAP).min(width * 1.35);
    let at = vec2(
        step.x * (index % cols) as f32,
        (height + TILE_GAP) * (index / cols) as f32,
    );
    Rect::from_min_size(body.min + at, vec2(width, height))
}

enum Control {
    Expand(BuildingType),
    Collapse,
    Close,
}

fn tabs(
    ui: &mut Ui,
    row: Rect,
    category: BuildingCategory,
    wanted: Option<BuildingCategory>,
    control: Control,
) -> Option<Action> {
    let mut action = None;
    let expanded = matches!(control, Control::Close);
    let open = !matches!(control, Control::Expand(_));
    let labelled = !expanded && row.width() >= 265.;
    let width = if labelled { 76. } else { row.height().min(32.) };
    let button = row.with_min_x(row.right() - width);
    let step = (row.width() - width - 4.) / 3.;
    for (i, tab) in BuildingCategory::ALL.into_iter().enumerate() {
        let at = row.min + vec2(step * i as f32, 0.);
        let r = Rect::from_min_size(at, vec2(step - 3., row.height()));
        let response = ui
            .interact(r, ui.id().with(("tab", tab)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(match tab {
                BuildingCategory::Civilian => "Found cities, gather resources and research upgrades.",
                BuildingCategory::Military => "Train troops, launch ships and build defences.",
                BuildingCategory::Wonder => "Each wonder can be built only once. The first empire to finish it keeps it. Other foundations are lost.",
            });
        let active = category == tab;
        let ink = if active {
            palette::GOLD_BRIGHT
        } else {
            palette::PARCHMENT
        };
        let p = ui.painter();
        if response.hovered() || active {
            p.rect_filled(
                r,
                3.,
                if active {
                    palette::CARD_SELECTED
                } else {
                    palette::BUTTON_HOVER
                },
            );
        }
        let text = tab.name();
        let size = if expanded { 16. } else { 13. };
        if step >= 85. || (!expanded && step >= 72.) {
            let g = theme::display_galley(ui, text, size, 0.3, ink);
            p.galley(r.center() - g.size() * 0.5, g, ink);
        } else {
            floating::label(p, r, text, size, ink);
        }
        p.hline(
            r.x_range(),
            r.bottom() - 1.,
            Stroke::new(
                1.,
                if active {
                    palette::GOLD
                } else {
                    palette::GOLD_DIM
                },
            ),
        );
        if active {
            theme::paint_diamond(
                p,
                r.center_bottom() - vec2(0., 1.),
                3.5,
                palette::GOLD_BRIGHT,
            );
        } else if wanted == Some(tab) {
            tutorial_glow(ui, r);
        }
        if response.clicked() {
            action = Some(Action::Tab(tab));
        }
    }
    let response = ui
        .interact(button, ui.id().with("expand"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if open {
            "Close catalog (Esc)"
        } else {
            "Open building catalog"
        });
    let p = ui.painter();
    p.rect(
        button,
        4.,
        if response.hovered() {
            palette::BUTTON_HOVER
        } else {
            palette::PLAQUE
        },
        Stroke::new(1., palette::GOLD_DIM),
        egui::StrokeKind::Inside,
    );
    let mut center = button.center();
    if labelled {
        floating::label(
            p,
            button.with_max_x(button.right() - 16.),
            "Catalog",
            14.,
            palette::GOLD_BRIGHT,
        );
        center.x = button.right() - 13.;
    }
    let line = Stroke::new(1.6, palette::GOLD_BRIGHT);
    for direction in [-1., 1.] {
        if expanded {
            let d = vec2(direction * 5., 5.);
            p.line_segment([center - d, center + d], line);
        } else {
            let y = if open { -2.5 } else { 2.5 };
            p.line_segment(
                [center + vec2(direction * 5., y), center - vec2(0., y)],
                line,
            );
        }
    }
    if response.clicked() {
        action = Some(match control {
            Control::Expand(first) => Action::Inspect(first),
            Control::Collapse | Control::Close => Action::Collapse,
        });
    }
    action
}

/// Above the menu it opens from and its control groups. Prefer shrinking the
/// list over moving the grid or obscuring the resources at the top.
fn catalog_rect(screen: Rect, hud: &BarLayout, category: BuildingCategory) -> Rect {
    // Its left edge is the menu's, unless that would put it over the
    // empires' scores on the right.
    let free = screen.right() - crate::ui::empires_panel::ROW.x - 4.;
    let menu = hud.commands.left();
    let width = if free - menu >= 782. {
        (free - menu).min(845.)
    } else {
        (screen.width() - 16.).clamp(0., 845.)
    };
    let left = menu.min(free - width).max(screen.left() + 8.);
    let top = screen.top() + crate::ui::top_bar_depth(screen.width()) + 8.;
    // On short windows use the space reserved for control groups, for all
    // the wonders to show at 720p, before allowing the catalog to overlap
    // the resource strip.
    let min_height = 220.;
    let whole = match category {
        BuildingCategory::Civilian => 372.,
        BuildingCategory::Military => min_height,
        BuildingCategory::Wonder => 396.,
    };
    let bottom = if hud.tabs.top() - 6. - top < whole {
        hud.panel_top() - 5.
    } else {
        hud.tabs.top() - 6.
    };
    let bottom = bottom
        .max((top + min_height).min(hud.panel_top() - 5.))
        .max(screen.top() + min_height + 6.)
        .min(screen.bottom() - 6.);
    let height = match category {
        BuildingCategory::Civilian => 530.,
        BuildingCategory::Military => 326.,
        BuildingCategory::Wonder => 550.,
    };
    let height = if width < 640. { 540. } else { height };
    let y = (bottom - height)
        .max(top.min(bottom - min_height))
        .max(screen.top() + 6.);
    Rect::from_min_max(pos2(left, y), pos2(left + width, bottom))
}

fn catalog(
    ui: &mut Ui,
    rect: Rect,
    category: BuildingCategory,
    wanted: Option<BuildingCategory>,
    entries: &[Entry],
    inspected: &Entry,
) -> Option<Action> {
    // Both scroll areas should advertise overflow before the mouse moves.
    ui.spacing_mut().scroll = egui::style::ScrollStyle {
        foreground_color: true,
        ..egui::style::ScrollStyle::solid()
    };
    let p = ui.painter();
    p.add(ui.visuals().window_shadow.as_shape(rect, 10));
    p.rect(
        rect,
        10.,
        palette::INK,
        Stroke::new(1.5, palette::GOLD),
        egui::StrokeKind::Inside,
    );
    p.rect_stroke(
        rect.shrink(4.),
        6.,
        Stroke::new(1., palette::GOLD_DIM.gamma_multiply(0.6)),
        egui::StrokeKind::Inside,
    );
    let compact = rect.height() < 500.;
    let inner = rect.shrink2(vec2(16., if compact { 9. } else { 12. }));
    let mut header = inner.with_max_y(inner.top() + if compact { 28. } else { 33. });
    if inner.width() >= 460. {
        let title = theme::display_galley(ui, "Build", 20., 1., palette::GOLD_BRIGHT);
        p.galley(
            header.left_center() - vec2(0., title.size().y / 2.),
            title,
            palette::GOLD_BRIGHT,
        );
        header.min.x += 93.;
    }
    let mut action = tabs(ui, header, category, wanted, Control::Close);
    let margin = if compact { 6. } else { 10. };
    let columns = if inner.width() >= 600. {
        3
    } else if inner.width() >= 400. {
        2
    } else {
        1
    };
    let grouped = category == BuildingCategory::Civilian
        && columns == 3
        && entries.len() == 13
        && entries[12].kind == BuildingType::TownCenter;
    let count = entries.len().div_ceil(columns) as f32;
    let heading = if grouped {
        if compact {
            20.
        } else {
            24.
        }
    } else {
        0.
    };
    let gap = if compact { 4. } else { 6. };
    let room = inner.bottom() - header.bottom() - 2. * margin;
    // Give the six rows of wonders room at 720p. On smaller screens
    // keep a readable minimum card size and let the list scroll.
    let footer = (room - (43. * count - gap + heading)).clamp(83., 115.);
    let stride = ((room - footer + gap - heading) / count).clamp(43., 66.);
    let details = inner.with_min_y(inner.bottom() - footer);
    let list = inner
        .with_min_y(header.bottom() + margin)
        .with_max_y(details.top() - margin);
    let mut focus = inspected;
    let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
    rows.set_clip_rect(list);
    egui::ScrollArea::vertical()
        .id_salt(("build_rows", category))
        .auto_shrink(false)
        .min_scrolled_height(0.)
        .show(&mut rows, |ui| {
            let size = vec2(ui.available_width(), count * stride - gap + heading);
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            let width = (area.width() + gap) / columns as f32;
            if grouped {
                for (i, label) in ["Gathering", "Industry", "City"].into_iter().enumerate() {
                    let name = theme::display_galley(ui, label, 13., 0.8, palette::GOLD);
                    ui.painter().galley(
                        area.min + vec2(width * i as f32 + 3., 0.),
                        name,
                        palette::GOLD,
                    );
                }
            }
            // The first twelve civilian entries are three columns of four.
            // A city is founded separately, across the bottom of the list.
            for (i, entry) in entries.iter().enumerate() {
                let (col, row, span) = if grouped && i < 12 {
                    (i / 4, i % 4, 1)
                } else if grouped && entry.kind == BuildingType::TownCenter {
                    (0, 4, 3)
                } else {
                    (i % columns, i / columns, 1)
                };
                let at = area.min + vec2(width * col as f32, heading + stride * row as f32);
                let cell = Rect::from_min_size(at, vec2(width * span as f32 - gap, stride - gap));
                let response =
                    ui.interact(cell, ui.id().with(("building", entry.kind)), Sense::click());
                if response.hovered() || response.gained_focus() {
                    focus = entry;
                }
                action = click(&response, entry).or(action);
                offer(
                    ui,
                    cell,
                    entry,
                    response.hovered() || inspected.kind == entry.kind,
                );
            }
        });
    ui.painter().hline(
        details.x_range(),
        details.top(),
        Stroke::new(1., palette::GOLD_DIM),
    );
    detail(ui, details.with_min_y(details.top() + margin), focus);
    action.or_else(|| (inspected.kind != focus.kind).then_some(Action::Inspect(focus.kind)))
}

fn offer(ui: &Ui, cell: Rect, entry: &Entry, selected: bool) {
    let tile = &entry.tile;
    let locked = tile.blocker.is_some() || tile.pin.is_some();
    let p = ui.painter().with_clip_rect(cell);
    let (fill, edge) = if selected {
        (palette::BUTTON_HOVER, palette::GOLD)
    } else if locked {
        (palette::PLAQUE, Color32::from_rgb(53, 69, 84))
    } else {
        (
            Color32::from_rgb(26, 50, 70),
            Color32::from_rgb(66, 88, 101),
        )
    };
    p.rect(
        cell,
        5.,
        fill,
        Stroke::new(1., edge),
        egui::StrokeKind::Inside,
    );
    let inner = cell.shrink(4.);
    let picture = inner.with_max_x(inner.left() + inner.height());
    if let Some(art) = tile.icon {
        art.paint(
            &p,
            picture,
            if locked {
                Color32::from_gray(132)
            } else {
                Color32::WHITE
            },
        );
    }
    let mut text = inner.with_min_x(picture.right() + 10.);
    if tile.pin == Some(true) {
        let pos = text.right_top() + vec2(-13., 2.);
        theme::paint_diamond(&p, pos + vec2(4., 5.), 5., palette::GOLD_BRIGHT);
        text.max.x -= 18.;
    }
    let ink = if locked {
        Color32::from_rgb(194, 196, 184)
    } else {
        palette::PARCHMENT
    };
    let wide = text.width() > 440.;
    let title = if wide {
        text.with_max_x(text.left() + 125.)
    } else {
        text.with_max_y(text.center().y)
    };
    let note = if wide {
        text.with_min_x(title.right() + 12.)
    } else {
        text.with_min_y(text.center().y)
    };
    let paint = |rect: Rect, label: &str, size: f32, ink| {
        let mut job = egui::text::LayoutJob::simple_singleline(
            label.to_owned(),
            FontId::proportional(size),
            ink,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width().max(1.));
        let g = p.layout_job(job);
        p.galley(rect.left_center() - vec2(0., g.size().y / 2.), g, ink);
    };
    paint(title, &tile.title, 15., ink);
    if let Some(why) = &tile.blocker {
        let short = why
            .split_once(" (")
            .or_else(|| why.split_once(": "))
            .map_or(why.as_str(), |(s, _)| s);
        paint(note, short, 13., palette::GOLD);
    } else if let Some(missing) = tile.checklist.iter().find(|c| !c.met) {
        paint(
            note,
            &format!("Requires {}", missing.text.to_lowercase()),
            13.,
            palette::GOLD,
        );
    } else if let Some(price) = &tile.price {
        let cost = cost::fit(
            &p,
            price,
            palette::PARCHMENT,
            &tile.short,
            note.width(),
            14.,
            10.,
        );
        cost.paint(
            &p,
            note.left_center() + vec2(cost.width() / 2., -cost.height() / 2.),
        );
    }
    if tile.glow {
        tutorial_glow(ui, cell);
    }
}

/// Keep the text stable when the pointer leaves a card to read the
/// requirements or pin it. Long descriptions scroll independently.
fn detail(ui: &mut Ui, rect: Rect, focus: &Entry) {
    let tile = &focus.tile;
    let mut body = rect;
    if let Some(art) = tile.icon.filter(|_| rect.width() > 530.) {
        let side = rect.height().min(86.);
        let icon = Rect::from_min_size(rect.min, vec2(side, side));
        art.paint(ui.painter(), icon, Color32::WHITE);
        body.min.x = icon.right() + 14.;
    }
    let mut text = ui.new_child(egui::UiBuilder::new().max_rect(body));
    text.set_clip_rect(body);
    egui::ScrollArea::vertical()
        .id_salt(("build_detail", focus.kind))
        .min_scrolled_height(0.)
        .auto_shrink(false)
        .show(&mut text, |ui| {
            ui.spacing_mut().item_spacing.y = if rect.height() < 100. { 1. } else { 3. };
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(&tile.title)
                        .font(theme::display_font(ui.ctx(), 17.))
                        .color(palette::GOLD_BRIGHT),
                );
                let footprint = if focus.kind == BuildingType::Wall {
                    "per tile".to_owned()
                } else {
                    format!("{0} × {0}", focus.footprint)
                };
                ui.label(egui::RichText::new(footprint).color(palette::PARCHMENT_DIM));
                if let Some(price) = &tile.price {
                    cost::line(ui, price, 14., palette::PARCHMENT, &tile.short);
                }
                if !tile.time.is_empty() {
                    ui.colored_label(palette::PARCHMENT_DIM, &tile.time);
                }
                if let Some(pinned) = tile.pin {
                    let label = if pinned {
                        "Right-click to unpin"
                    } else {
                        "Right-click to pin"
                    };
                    ui.label(
                        egui::RichText::new(label)
                            .size(14.)
                            .color(palette::GOLD_BRIGHT),
                    );
                }
            });
            if let Some(reason) = &tile.blocker {
                tooltip::line(ui, reason, palette::DANGER);
            }
            if tile.unaffordable() {
                cost::row(ui, "Short by", &tile.short, palette::DANGER, &tile.short);
            }
            for line in &tile.checklist {
                super::checklist_line(ui, line);
            }
            tooltip::line(ui, &tile.tooltip, palette::PARCHMENT);
        });
}

#[cfg(test)]
mod tests;
