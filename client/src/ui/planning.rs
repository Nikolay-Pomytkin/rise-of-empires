//! Planning aids are read-only. The placement plaque uses the Crown card and
//! passes clicks through to the normal placement handler. The city ledger
//! stays inside the HUD and uses the tooltip type and spacing.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect, Stroke};
use shared::{BuildingType, ResourceBundle, ResourceType};

use super::theme::{self, palette};
use crate::input::BuildingPlacementState;
use crate::planning::{Forecast, Overview};
use crate::session::SimSession;

/// Vertical gap shared with the HUD tooltips.
const GAP: f32 = 4.0;
/// Display-font tracking on the selection heading.
const TRACKING: f32 = 0.55;

pub(super) fn placement_prompt(
    mut contexts: EguiContexts,
    placement: Res<BuildingPlacementState>,
    session: NonSend<SimSession>,
    cities: Res<crate::cities::CityNames>,
) {
    let Some(kind) = placement.placing else {
        return;
    };
    if session.watching() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let (building, cost, slots) = {
        let Some(def) = session.info.as_ref().and_then(|i| i.building_def(kind)) else {
            return;
        };
        (def.name.clone(), def.cost, def.work.map_or(0, |w| w.slots))
    };
    let plan = placement
        .forecast
        .as_ref()
        .filter(|p| p.kind == kind && placement.blocked.is_none());
    let name = plan.and_then(|p| p.city).and_then(|id| cities.of(id));
    let title = match name {
        Some(city) => format!("{building}  ·  {city}"),
        None => format!("Placing {building}"),
    };
    let mut notes = plan
        .map(|p| forecast_notes(p, placement.claims.len(), slots))
        .unwrap_or_default();
    let ready = if kind != BuildingType::Wall {
        "Click to place  ·  Esc to cancel"
    } else {
        if let Some(note) = &placement.wall_note {
            notes.push((note.clone(), palette::PARCHMENT));
        }
        if placement.wall_from.is_none() {
            "Click your border or beach to start the wall  ·  Esc to cancel"
        } else {
            "Click where the wall ends  ·  Esc to cancel"
        }
    };
    let (footer, alarm) = match &placement.blocked {
        Some(reason) => (reason.clone(), true),
        None => (ready.to_owned(), false),
    };
    let price = (cost != ResourceBundle::ZERO).then(|| Price {
        cost,
        short: super::cost::shortfall(&cost, &stock(&session)),
        each: kind == BuildingType::Wall,
    });
    show_prompt(ctx, &title, price.as_ref(), &notes, &footer, alarm);
}

/// What the player is holding, for colouring a price they cannot pay.
fn stock(session: &SimSession) -> ResourceBundle {
    session
        .current
        .as_ref()
        .and_then(|world| {
            world
                .players
                .iter()
                .find(|player| player.id == session.player)
        })
        .map(|player| player.resources)
        .unwrap_or(ResourceBundle::ZERO)
}

struct Price {
    cost: ResourceBundle,
    short: ResourceBundle,
    /// A wall's price is one piece. The note above says how many pieces.
    each: bool,
}

/// The floating Crown card. `map_label` keeps it from taking the pointer.
fn show_prompt(
    ctx: &egui::Context,
    title: &str,
    price: Option<&Price>,
    notes: &[(String, Color32)],
    footer: &str,
    alarm: bool,
) -> Rect {
    // On a small screen the tutorial objective can cover the end of
    // the refusal or the forecast. Keep the plaque beside it.
    let screen = ctx.viewport_rect();
    let right = ctx.memory(|m| {
        let id = egui::Id::new("tutorial_goal");
        m.areas()
            .is_visible(&egui::LayerId::new(egui::Order::Foreground, id))
            .then(|| m.area_rect(id))
            .flatten()
            .map_or(screen.right(), |r| r.left() - 8.)
    });
    let width = (right - screen.left() - 40.).clamp(100., 350.);
    let shift = (right - screen.center().x - width * 0.5 - 14.).min(0.);
    theme::map_label("placement_indicator")
        .anchor(
            Align2::CENTER_TOP,
            [shift, super::top_bar::below_center(ctx)],
        )
        .show(ctx, |ui| {
            let frame = crown_card(ui);
            let panel = frame.show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = GAP;
                prompt_title(ui, title, width);
                ui.separator();
                if let Some(price) = price {
                    super::cost::row(
                        ui,
                        if price.each { "Each piece" } else { "Cost" },
                        &price.cost,
                        palette::GOLD,
                        &price.short,
                    );
                }
                for (text, color) in notes {
                    super::tooltip::line(ui, text, *color);
                }
                super::tooltip::line(
                    ui,
                    footer,
                    if alarm {
                        palette::DANGER
                    } else {
                        palette::PARCHMENT_DIM
                    },
                );
            });
            inner_rule(ui.painter(), panel.response.rect);
        })
        .response
        .rect
}

/// Same ink, gold edge and inner rule as the floating Crown panels.
fn crown_card(ui: &egui::Ui) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(10, 26, 40, 241))
        .stroke(Stroke::new(1.25, palette::GOLD))
        .corner_radius(egui::CornerRadius::same(11))
        .inner_margin(egui::Margin::symmetric(12, 10))
        .shadow(ui.visuals().window_shadow)
}

fn inner_rule(painter: &egui::Painter, rect: Rect) {
    painter.rect_stroke(
        rect.shrink(4.0),
        7.0,
        Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.55)),
        egui::StrokeKind::Inside,
    );
}

fn prompt_title(ui: &mut egui::Ui, text: &str, width: f32) {
    let size = if width < 260.0 { 15.0 } else { 17.0 };
    let galley =
        theme::display_galley_within(ui, text, size, TRACKING, palette::GOLD_BRIGHT, width);
    let (rect, _) =
        ui.allocate_exact_size(vec2(width, galley.size().y.max(24.0)), egui::Sense::hover());
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        palette::GOLD_BRIGHT,
    );
}

fn forecast_notes(p: &Forecast, nodes: usize, limit: u32) -> Vec<(String, Color32)> {
    let mut notes = Vec::new();
    if let Some(w) = p.work.as_ref().filter(|w| w.slots == 0) {
        notes.push((
            format!(
                "Explore nearby {} sites to estimate jobs and output",
                w.resource.word()
            ),
            palette::PARCHMENT_DIM,
        ));
    } else if let Some(w) = &p.work {
        let mut details = Vec::new();
        if nodes > 0 {
            let what = match w.resource {
                ResourceType::Wood => "tree",
                ResourceType::Stone => "peak",
                _ => "site",
            };
            details.push(format!("{nodes}/{limit} {what}s"));
        }
        let role = if w.scholars { "scholar" } else { "worker" };
        details.push(format!(
            "{} {role}{}",
            w.slots,
            if w.slots == 1 { "" } else { "s" }
        ));
        details.push(format!(
            "{} {}/min at full staff",
            w.per_minute,
            w.resource.word()
        ));
        notes.push((details.join("  ·  "), palette::PARCHMENT));
        if w.boost > 0 {
            notes.push((format!("Includes +{}% city bonus", w.boost), palette::BONUS));
        }
    }
    if let Some(b) = &p.improvement {
        let n = b.plots.len();
        let resource = b.resource.word();
        if n == 0 {
            notes.push((
                format!(
                    "+{}% {resource}  ·  No workplaces to improve yet",
                    b.percent
                ),
                palette::PARCHMENT_DIM,
            ));
        } else {
            notes.push((
                format!(
                    "+{}% {resource} at {n} workplace{}",
                    b.percent,
                    if n == 1 { "" } else { "s" }
                ),
                palette::BONUS,
            ));
            notes.push((
                format!("+{}/min now  ·  +{}/min at full staff", b.now, b.full),
                palette::GOLD_BRIGHT,
            ));
        }
    }
    if let Some(growth) = &p.growth {
        notes.push((growth.clone(), palette::GOLD_BRIGHT));
    } else if p.city.is_none() && p.kind != BuildingType::TownCenter {
        notes.push((
            "Outside the city circle  ·  No growth credit".to_owned(),
            palette::PARCHMENT_DIM,
        ));
    }
    if p.road.path.is_empty() && p.kind != BuildingType::TownCenter {
        notes.push(("No road connection".to_owned(), palette::PARCHMENT_DIM));
    }
    notes
}

/// Opens a city's overview from its place `at` beside the city's size, or,
/// in the overview's corner, goes back from it.
pub(super) fn overview_button(ui: &mut egui::Ui, at: Option<Rect>) -> bool {
    let open = at.is_none();
    let rect = at.unwrap_or_else(|| {
        let size = vec2(56., 22.);
        Rect::from_min_size(ui.max_rect().right_top() - vec2(size.x, 0.), size)
    });
    let response = ui
        .interact(rect, ui.id().with("overview"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let (fill, edge, ink) = if open {
        (palette::CARD_SELECTED, palette::GOLD, palette::GOLD_BRIGHT)
    } else if response.hovered() {
        (palette::BUTTON_HOVER, palette::GOLD, palette::PARCHMENT)
    } else {
        (palette::INK_DEEP, palette::GOLD_DIM, palette::PARCHMENT)
    };
    ui.painter().rect(
        rect,
        4.0,
        fill,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    let label = if open { "Back" } else { "Overview" };
    let mut font = 12.0;
    let galley = loop {
        let galley = theme::display_galley(ui, label, font, 0.35, ink);
        if galley.size().x <= rect.width() - 8.0 || font <= 9.0 {
            break galley;
        }
        font -= 0.5;
    };
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, ink);
    response.clicked()
}

pub(super) fn jobs(report: &Overview) -> String {
    let assigned: u32 = report.rows.iter().map(|(_, s)| s.assigned).sum();
    let slots: u32 = report.rows.iter().map(|(_, s)| s.slots).sum();
    format!("{assigned}/{slots} jobs filled")
}

/// The overview's name, and a row of its table.
const LEDGER_HEAD: f32 = 26.0;
const LEDGER_ROW: f32 = 17.0;
/// Under this width a resource goes by its icon alone.
const LEDGER_NAMES: f32 = 330.0;

/// What the overview says in words, above its table and below it.
fn overview_notes(report: &Overview, summary: Option<&str>) -> [Vec<(String, Color32)>; 2] {
    let progress = report.size.progress(report.types);
    let suggest = if report.suggestions.is_empty() {
        String::new()
    } else {
        format!("  ·  Add {}", report.suggestions.join(" or "))
    };
    let mut above = vec![(format!("{progress}{suggest}"), palette::GOLD_BRIGHT)];
    let mut below = Vec::new();
    if report.rows.is_empty() {
        above.push((
            "No workplaces yet. Build a workplace and assign workers to start production."
                .to_owned(),
            palette::PARCHMENT_DIM,
        ));
    } else {
        let active: u32 = report.rows.iter().map(|(_, s)| s.active).sum();
        above.push((
            format!("{}  ·  {active} working", jobs(report)),
            palette::PARCHMENT,
        ));
        below.push((
            "Output a minute, now and with every job filled.".to_owned(),
            palette::PARCHMENT_DIM,
        ));
    }
    if let Some(summary) = summary {
        below.push((summary.to_owned(), palette::PARCHMENT_DIM));
    }
    [above, below]
}

fn note_font() -> FontId {
    FontId::proportional(13.0)
}

/// How tall the overview is in full, for the box to make room for it.
pub(super) fn overview_height(
    ctx: &egui::Context,
    width: f32,
    report: &Overview,
    summary: Option<&str>,
) -> f32 {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let words: f32 = overview_notes(report, summary)
        .iter()
        .flatten()
        .map(|(text, color)| {
            let text = painter.layout(text.clone(), note_font(), *color, width);
            text.size().y + GAP
        })
        .sum();
    let table = if report.rows.is_empty() {
        0.0
    } else {
        (report.rows.len() + 1) as f32 * LEDGER_ROW + 2.0 * GAP
    };
    LEDGER_HEAD + GAP + words + table
}

pub(super) fn city_overview(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    report: &Overview,
    summary: Option<&str>,
) {
    let title_size = if width >= 180.0 { 18.0 } else { 16.0 };
    let header = theme::display_galley_within(
        ui,
        name,
        title_size,
        TRACKING,
        palette::GOLD_BRIGHT,
        (width - 64.0).max(1.0),
    );
    ui.spacing_mut().item_spacing.y = GAP;
    let (rect, _) = ui.allocate_exact_size(vec2(width, LEDGER_HEAD), egui::Sense::hover());
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - 2.0 - header.size().y * 0.5),
        header,
        palette::GOLD_BRIGHT,
    );
    let [above, below] = overview_notes(report, summary);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .min_scrolled_height(0.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = GAP;
            let width = ui.available_width();
            let note = |ui: &mut egui::Ui, (text, color): &(String, Color32)| {
                let text = egui::RichText::new(text).font(note_font()).color(*color);
                ui.add(egui::Label::new(text).wrap());
            };
            for words in &above {
                note(ui, words);
            }
            if !report.rows.is_empty() {
                let rows = (report.rows.len() + 1) as f32;
                let size = vec2(width, rows * LEDGER_ROW + GAP);
                let (table, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                paint_ledger(ui.painter(), table.with_max_y(table.bottom() - GAP), report);
            }
            for words in &below {
                note(ui, words);
            }
        });
}

/// A row for each resource the city's workplaces bring in: who works there,
/// the city's bonus, and what they make.
fn paint_ledger(painter: &egui::Painter, table: Rect, report: &Overview) {
    let width = table.width();
    let narrow = width < LEDGER_NAMES;
    let columns = if narrow {
        [0.34, 0.62, 0.81, 0.99]
    } else {
        [0.38, 0.64, 0.81, 0.99]
    };
    let cell = |row: usize, x: f32, value: &str, color: Color32, align: Align2| {
        let y = table.top() + LEDGER_ROW * (row as f32 + 0.5);
        painter.text(
            pos2(table.left() + x * width, y),
            align,
            value,
            FontId::proportional(12.5),
            color,
        );
    };
    for (x, label) in columns.into_iter().zip(["Staff", "Bonus", "Now", "Full"]) {
        cell(0, x, label, palette::PARCHMENT_DIM, Align2::RIGHT_CENTER);
    }
    painter.hline(
        table.x_range(),
        table.top() + LEDGER_ROW,
        Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.6)),
    );
    for (row, (kind, s)) in report.rows.iter().enumerate() {
        let row = row + 1;
        let y = table.top() + LEDGER_ROW * (row as f32 + 0.5);
        theme::paint_resource_glyph_scaled(painter, pos2(table.left() + 9.0, y), *kind, 0.9);
        if !narrow {
            let name = 22.0 / width;
            cell(
                row,
                name,
                kind.word(),
                palette::PARCHMENT,
                Align2::LEFT_CENTER,
            );
        }
        let (bonus, ink) = if s.boosted == 0 {
            ("–".to_owned(), palette::PARCHMENT_DIM)
        } else if s.boosted == s.sites {
            (format!("+{}%", s.boost), palette::BONUS)
        } else {
            (
                format!("+{}% {}/{}", s.boost, s.boosted, s.sites),
                palette::BONUS,
            )
        };
        let values = [
            (format!("{}/{}", s.assigned, s.slots), palette::PARCHMENT),
            (bonus, ink),
            (s.now.to_string(), palette::GOLD_BRIGHT),
            (s.full.to_string(), palette::PARCHMENT_DIM),
        ];
        for (x, (value, color)) in columns.into_iter().zip(values) {
            cell(row, x, &value, color, Align2::RIGHT_CENTER);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planning::{Approach, Output};
    use crate::ui::hud_bar::show_panel;
    use shared::EntityId;

    fn pass(ctx: &egui::Context, screen: Rect, pointer: egui::Pos2) {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..default()
        });
    }

    #[test]
    fn the_placement_plaque_lets_the_pointer_through_on_narrow_and_wide_screens() {
        let ctx = egui::Context::default();
        let price = Price {
            cost: ResourceBundle::new(0, 100, 0),
            short: ResourceBundle::new(0, 40, 0),
            each: false,
        };
        for (width, price) in [(720.0, None), (1440.0, Some(&price))] {
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 800.0));
            let pointer = pos2(width * 0.5, crate::ui::top_bar::top_bar_depth(width) + 28.0);
            let mut rect = Rect::NOTHING;
            for _ in 0..2 {
                pass(&ctx, screen, pointer);
                rect = show_prompt(
                    &ctx,
                    "Placing Granary",
                    price,
                    &[(
                        "+14/min now  ·  +28/min at full staff".to_owned(),
                        palette::PARCHMENT,
                    )],
                    "Click to place  ·  Esc to cancel",
                    false,
                );
                ctx.end_pass().drop_without_applying_deltas();
            }
            assert!(rect.contains(pointer), "{width}: {rect:?} {pointer:?}");
            assert!(!crate::ui::pointer_over_ui(&ctx), "{width}");
        }
    }

    #[test]
    fn the_tutorial_leaves_room_for_the_placement_message() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(960., 600.));
        let mut plaque = Rect::NOTHING;
        let objective = Rect::from_min_size(pos2(580., 110.), vec2(368., 210.));
        for _ in 0..3 {
            pass(&ctx, screen, pos2(380., 155.));
            egui::Area::new(egui::Id::new("tutorial_goal"))
                .order(egui::Order::Foreground)
                .fixed_pos(objective.min)
                .show(&ctx, |ui| ui.set_min_size(objective.size()));
            plaque = show_prompt(
                &ctx,
                "Placing Mine",
                None,
                &[],
                "Needs an unclaimed peak within 7 tiles that workers can reach",
                true,
            );
            ctx.end_pass().drop_without_applying_deltas();
        }
        assert!(screen.contains_rect(plaque) && !plaque.intersects(objective));
        assert!(!crate::ui::pointer_over_ui(&ctx));
    }

    #[test]
    fn a_forecast_keeps_its_jobs_reward_and_road() {
        let work = Output {
            resource: ResourceType::Wood,
            scholars: false,
            slots: 4,
            per_minute: 40,
            boost: 15,
        };
        let connected = Forecast {
            kind: BuildingType::LumberCamp,
            city: Some(EntityId(3)),
            growth: Some("Large City on completion".to_owned()),
            work: Some(work),
            improvement: None,
            road: Approach {
                path: vec![(1, 2)],
                ..default()
            },
        };
        let notes = forecast_notes(&connected, 2, 4);
        assert_eq!(
            notes[0].0,
            "2/4 trees  ·  4 workers  ·  40 wood/min at full staff"
        );
        assert_eq!(notes[1].0, "Includes +15% city bonus");
        assert_eq!(notes[2].0, "Large City on completion");
        assert_eq!(notes.len(), 3);

        let outlying = Forecast {
            kind: BuildingType::Farm,
            city: None,
            growth: None,
            work: None,
            improvement: Some(crate::planning::Improvement {
                resource: ResourceType::Food,
                percent: 25,
                plots: vec![(Vec2::ZERO, 1.0)],
                now: 14,
                full: 28,
            }),
            road: Approach::default(),
        };
        let notes = forecast_notes(&outlying, 0, 0);
        assert_eq!(notes[0].0, "+25% food at 1 workplace");
        assert_eq!(notes[1].0, "+14/min now  ·  +28/min at full staff");
        assert_eq!(notes[2].0, "Outside the city circle  ·  No growth credit");
        assert_eq!(notes[3].0, "No road connection");
    }

    #[test]
    fn jobs_count_assigned_workers_against_every_slot() {
        let report = Overview {
            size: crate::cities::CitySize::Small,
            types: 2,
            suggestions: vec![],
            rows: vec![
                (
                    ResourceType::Wood,
                    crate::planning::Sector {
                        assigned: 2,
                        slots: 5,
                        ..default()
                    },
                ),
                (
                    ResourceType::Food,
                    crate::planning::Sector {
                        assigned: 1,
                        slots: 1,
                        ..default()
                    },
                ),
            ],
        };
        assert_eq!(jobs(&report), "3/6 jobs filled");
    }

    fn full_report() -> Overview {
        let sector = || crate::planning::Sector {
            sites: 1,
            ..default()
        };
        Overview {
            size: crate::cities::CitySize::Small,
            types: 1,
            suggestions: vec!["Library".into()],
            rows: ResourceType::ALL
                .map(|resource| (resource, sector()))
                .into(),
        }
    }

    fn toggle_overview(section: Rect, screen: egui::Vec2) {
        let ctx = egui::Context::default();
        let report = full_report();
        // Opened from its place in the city's box, left from the corner.
        let place = Rect::from_min_size(section.right_top() + vec2(-90., 44.), vec2(70., 20.));
        let corner = section.right_top() + vec2(-40., 21.);
        let mut open = false;
        for (want, at) in [(true, place.center()), (false, corner)] {
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: default(),
            };
            for event in [None, None, Some(button(true)), Some(button(false))] {
                let mut events = vec![egui::Event::PointerMoved(at)];
                events.extend(event);
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, screen)),
                    events,
                    ..default()
                });
                show_panel(
                    &ctx,
                    "selection_panel",
                    section,
                    crate::settings::HudLayout::Crown,
                    |ui, width| {
                        if open {
                            city_overview(ui, width, "Versailles", &report, Some("Settled"));
                        }
                        if overview_button(ui, (!open).then_some(place)) {
                            open = !open;
                        }
                    },
                );
                ctx.end_pass().drop_without_applying_deltas();
            }
            assert_eq!(open, want);
            assert!(crate::ui::pointer_over_ui(&ctx));
        }
    }

    #[test]
    fn the_overview_can_be_opened_and_closed_in_the_smallest_box() {
        toggle_overview(
            Rect::from_min_size(pos2(14., 304.), vec2(204., 163.)),
            vec2(800., 480.),
        );
    }

    #[test]
    fn the_overview_can_be_opened_and_closed_in_the_usual_box() {
        toggle_overview(
            Rect::from_min_size(pos2(18., 676.), vec2(256., 206.)),
            vec2(1600., 900.),
        );
    }

    #[test]
    fn a_box_as_tall_as_the_overview_asks_for_shows_all_of_it() {
        let report = full_report();
        for width in [180., 232., 330.] {
            let ctx = egui::Context::default();
            let summary = Some("Farms 5 / 6 · granary · lumber mill · smelter · market");
            let mode = crate::settings::HudLayout::Crown;
            // An area is measured in its first frame and shown in its next.
            let mut words = Vec::new();
            let mut section = Rect::NOTHING;
            for _ in 0..2 {
                ctx.begin_pass(egui::RawInput::default());
                let height = overview_height(&ctx, width, &report, summary);
                section = Rect::from_min_size(pos2(10., 10.), vec2(width + 24., height + 20.));
                show_panel(&ctx, "selection_panel", section, mode, |ui, width| {
                    city_overview(ui, width, "Versailles", &report, summary);
                });
                let output = ctx.end_pass();
                words = output
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::Shape::Text(text) => Some(text.visual_bounding_rect()),
                        _ => None,
                    })
                    .collect();
                output.drop_without_applying_deltas();
            }
            assert!(words.len() > 30, "{width} has only {}", words.len());
            let inside = section.shrink2(vec2(11., 6.));
            for at in words {
                assert!(inside.contains_rect(at), "{width}: {at:?} in {inside:?}");
            }
        }
    }
}
