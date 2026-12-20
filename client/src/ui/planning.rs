//! Planning aids are read-only. Map marks and the plaque pass clicks through
//! to the normal placement handler. The city ledger stays inside the HUD.
use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Rect};
use shared::{BuildingType, ResourceType};

use super::theme::{self, palette};
use crate::input::BuildingPlacementState;
use crate::planning::{Forecast, Overview};
use crate::session::SimSession;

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
    let Some(def) = session.info.as_ref().and_then(|i| i.building_def(kind)) else {
        return;
    };
    let plan = placement
        .forecast
        .as_ref()
        .filter(|p| p.kind == kind && placement.blocked.is_none());
    let name = plan.and_then(|p| p.city).and_then(|id| cities.of(id));
    let title = match name {
        Some(city) => format!("{}  ·  {city}", def.name),
        None => format!("Placing {}", def.name),
    };
    theme::map_label("placement_indicator")
        .anchor(Align2::CENTER_TOP, [0.0, super::top_bar::below_center(ctx)])
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.set_width(350.0_f32.min(ctx.viewport_rect().width() - 40.0));
                ui.vertical_centered(|ui| {
                    let title = theme::display_galley_within(
                        ui,
                        &title,
                        15.0,
                        1.0,
                        palette::GOLD_BRIGHT,
                        ui.available_width(),
                    );
                    let (rect, _) = ui.allocate_exact_size(title.size(), egui::Sense::hover());
                    ui.painter().galley(rect.min, title, palette::GOLD_BRIGHT);
                    if let Some(p) = plan {
                        forecast_lines(
                            ui,
                            p,
                            placement.claims.len(),
                            def.work.map_or(0, |w| w.slots),
                        );
                    }
                    let ready = if kind != BuildingType::Wall {
                        "Click to place  ·  Esc to cancel"
                    } else {
                        if let Some(note) = &placement.wall_note {
                            line(ui, note, palette::PARCHMENT);
                        }
                        if placement.wall_from.is_none() {
                            "Click your border or beach to start the wall  ·  Esc to cancel"
                        } else {
                            "Click where the wall ends  ·  Esc to cancel"
                        }
                    };
                    if let Some(reason) = &placement.blocked {
                        line(ui, reason, palette::DANGER);
                    } else {
                        ui.label(
                            egui::RichText::new(ready)
                                .size(11.5)
                                .color(palette::PARCHMENT_DIM),
                        );
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
        });
}

fn line(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(egui::RichText::new(text).size(12.5).color(color));
}

fn forecast_lines(ui: &mut egui::Ui, p: &Forecast, nodes: usize, limit: u32) {
    if let Some(w) = p.work.as_ref().filter(|w| w.slots == 0) {
        line(
            ui,
            &format!(
                "Explore nearby {} sites to estimate jobs and output",
                w.resource.word()
            ),
            palette::PARCHMENT,
        );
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
        line(ui, &details.join("  ·  "), palette::PARCHMENT);
        if w.boost > 0 {
            line(
                ui,
                &format!("Includes +{}% city bonus", w.boost),
                palette::BONUS,
            );
        }
    }
    if let Some(b) = &p.improvement {
        let n = b.plots.len();
        let resource = b.resource.word();
        if n == 0 {
            line(
                ui,
                &format!(
                    "+{}% {resource}  ·  No workplaces to improve yet",
                    b.percent
                ),
                palette::PARCHMENT,
            );
        } else {
            line(
                ui,
                &format!(
                    "+{}% {resource} at {n} workplace{}",
                    b.percent,
                    if n == 1 { "" } else { "s" }
                ),
                palette::BONUS,
            );
            line(
                ui,
                &format!("+{}/min now  ·  +{}/min at full staff", b.now, b.full),
                palette::PARCHMENT,
            );
        }
    }
    if let Some(growth) = &p.growth {
        line(ui, growth, palette::GOLD_BRIGHT);
    } else if p.city.is_none() && p.kind != BuildingType::TownCenter {
        line(
            ui,
            "Outside the city circle  ·  No growth credit",
            palette::PARCHMENT,
        );
    }
    if p.road.path.is_empty() && p.kind != BuildingType::TownCenter {
        line(ui, "No road connection", palette::PARCHMENT_DIM);
    }
}

pub(super) fn overview_button(ui: &mut egui::Ui, open: bool) -> bool {
    let size = vec2(92., 26.);
    let rect = Rect::from_min_size(ui.max_rect().right_top() - vec2(size.x, 0.), size);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        theme::text_chip(ui, if open { "Back" } else { "Overview" }, open, true, size).clicked()
    })
    .inner
}

pub(super) fn jobs(report: &Overview) -> String {
    let assigned: u32 = report.rows.iter().map(|(_, s)| s.assigned).sum();
    let slots: u32 = report.rows.iter().map(|(_, s)| s.slots).sum();
    format!("{assigned}/{slots} jobs filled")
}

pub(super) fn city_overview(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    report: &Overview,
    summary: Option<&str>,
) {
    let header = theme::display_galley_within(
        ui,
        name,
        16.,
        1.,
        palette::GOLD_BRIGHT,
        (width - 105.).max(1.),
    );
    let (rect, _) = ui.allocate_exact_size(vec2(width, 25.), egui::Sense::hover());
    ui.painter()
        .galley(rect.min + vec2(0., 2.), header, palette::GOLD_BRIGHT);
    let active: u32 = report.rows.iter().map(|(_, s)| s.active).sum();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            let progress = report.size.progress(report.types);
            let suggest = if report.suggestions.is_empty() {
                String::new()
            } else {
                format!("  ·  Add {}", report.suggestions.join(" or "))
            };
            line(ui, &format!("{progress}{suggest}"), palette::GOLD_BRIGHT);
            if report.rows.is_empty() {
                line(
                    ui,
                    "No workplaces yet. Build a workplace and assign workers to start production.",
                    palette::PARCHMENT,
                );
            } else {
                line(
                    ui,
                    &format!(
                        "{}  ·  {active} working  ·  Workplace output per minute",
                        jobs(report)
                    ),
                    palette::PARCHMENT,
                );
                let narrow = ui.available_width() < 350.;
                let width = ui.available_width();
                let col = |t: f32| if narrow { t * 0.95 } else { t };
                let mut row = |item: Option<(ResourceType, &crate::planning::Sector)>| {
                    let (r, _) = ui.allocate_exact_size(vec2(width, 17.), egui::Sense::hover());
                    let paint = ui.painter();
                    let text = |x: f32, v: &str, color, align| {
                        paint.text(
                            pos2(r.left() + x * width, r.center().y),
                            align,
                            v,
                            FontId::proportional(if narrow { 11. } else { 12. }),
                            color,
                        );
                    };
                    let cols = [col(0.38), col(0.64), 0.81, 0.99];
                    if let Some((kind, s)) = item {
                        theme::paint_resource_glyph(paint, pos2(r.left() + 9., r.center().y), kind);
                        if !narrow {
                            text(
                                22. / width,
                                kind.word(),
                                palette::PARCHMENT,
                                Align2::LEFT_CENTER,
                            );
                        }
                        let bonus = if s.boosted == 0 {
                            "–".to_owned()
                        } else if s.boosted == s.sites {
                            format!("+{}%", s.boost)
                        } else {
                            format!("+{}% {}/{}", s.boost, s.boosted, s.sites)
                        };
                        for ((x, v), color) in cols
                            .into_iter()
                            .zip([
                                format!("{}/{}", s.assigned, s.slots),
                                bonus,
                                s.now.to_string(),
                                s.full.to_string(),
                            ])
                            .zip([
                                palette::PARCHMENT,
                                palette::BONUS,
                                palette::GOLD_BRIGHT,
                                palette::PARCHMENT,
                            ])
                        {
                            text(x, &v, color, Align2::RIGHT_CENTER);
                        }
                    } else {
                        if !narrow {
                            text(0., "Resource", palette::PARCHMENT_DIM, Align2::LEFT_CENTER);
                        }
                        for (x, label) in cols.into_iter().zip(["Staff", "Bonus", "Now", "Full"]) {
                            text(x, label, palette::PARCHMENT_DIM, Align2::RIGHT_CENTER);
                        }
                    }
                };
                row(None);
                for (kind, s) in &report.rows {
                    row(Some((*kind, s)));
                }
            }
            if let Some(summary) = summary {
                line(ui, summary, palette::PARCHMENT_DIM);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::hud_bar::show_panel;

    #[test]
    fn the_overview_can_be_opened_and_closed_inside_a_narrow_hud() {
        let ctx = egui::Context::default();
        let section = Rect::from_min_size(pos2(630., 440.), vec2(290., 180.));
        let at = section.right_top() + vec2(-60., 25.);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: default(),
        };
        let report = Overview {
            size: crate::cities::CitySize::Small,
            types: 1,
            suggestions: vec!["Library".into()],
            rows: ResourceType::ALL
                .map(|r| {
                    (
                        r,
                        crate::planning::Sector {
                            sites: 1,
                            ..default()
                        },
                    )
                })
                .into_iter()
                .collect(),
        };
        let mut open = false;
        for want in [true, false] {
            for event in [None, None, Some(button(true)), Some(button(false))] {
                let mut events = vec![egui::Event::PointerMoved(at)];
                events.extend(event);
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(920., 620.))),
                    events,
                    ..default()
                });
                let mode = Default::default();
                show_panel(&ctx, "selection_panel", section, mode, |ui, width| {
                    if open {
                        city_overview(ui, width, "Versailles", &report, None);
                    } else {
                        ui.allocate_exact_size(vec2(width, 124.), egui::Sense::hover());
                    }
                    if overview_button(ui, open) {
                        open = !open;
                    }
                });
                ctx.end_pass().drop_without_applying_deltas();
            }
            assert_eq!(open, want);
            assert!(crate::ui::pointer_over_ui(&ctx));
        }
    }
}
