//! Population, cities, rare resources and goals in the Crown strip.
use std::collections::BTreeMap;

use bevy_egui::egui::{self, vec2, Color32, Rect};
use shared::{BuildingType, EntityId, EntityType, PlayerSnapshot, WorldSnapshot};

use super::{
    goals_panel::GoalsPanel,
    theme::{self, palette},
    top_bar,
};
use crate::keys::{Action, Keys};
use crate::session::{MatchInfo, SimSession};

pub(super) fn start_column(ctx: &egui::Context, bottom: f32) {
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(COLUMN_BOTTOM), bottom));
}

/// The key the bottom of what is stacked under the strip (the goals panel
/// or the pin tracker, if up; else the strip itself) is kept under this
/// frame, for the plaques drawn below it (hints, the tutorial's step).
const COLUMN_BOTTOM: &str = "right_column_bottom";

/// Note that something stacked under the strip reaches down to `bottom`.
pub fn column_reaches(ctx: &egui::Context, bottom: f32) {
    let id = egui::Id::new(COLUMN_BOTTOM);
    ctx.data_mut(|data| {
        let lowest = data.get_temp::<f32>(id).unwrap_or(0.0).max(bottom);
        data.insert_temp(id, lowest);
    });
}

/// Where a plaque in the top right corner goes: `at` from the top, or
/// under whatever is stacked under the strip if that reaches lower.
pub fn below_column(ctx: &egui::Context, at: f32) -> f32 {
    let bottom = ctx.data(|data| data.get_temp::<f32>(egui::Id::new(COLUMN_BOTTOM)));
    bottom.map_or(at, |bottom| at.max(bottom + 8.0))
}

/// How many cities `player` has (town centers, founded or going up) and how
/// many they may have.
pub fn cities(
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
) -> Option<(usize, usize)> {
    let info = session.info.as_ref()?;
    let limit = info.modifiers(player, snapshot).city_limit() as usize;
    let towns = snapshot
        .entities
        .iter()
        .filter(|e| {
            e.owner == Some(player.id)
                && e.entity_type == EntityType::Building(BuildingType::TownCenter)
        })
        .count();
    Some((towns, limit))
}

pub(super) fn show(
    ui: &egui::Ui,
    rect: Rect,
    session: &SimSession,
    snapshot: &WorldSnapshot,
    player: &PlayerSnapshot,
    goals: &mut GoalsPanel,
    keys: &Keys,
) {
    let cities = cities(session, snapshot, player);
    let goals_info = session
        .info
        .as_ref()
        .filter(|info| !info.goals().is_empty());
    // Give population the most room, then cities and goals. Keep the
    // controls close to the portrait even on ultrawide monitors.
    let weight = 1.35
        + 0.75
        + if cities.is_some() { 1.0 } else { 0.0 }
        + if goals_info.is_some() { 1.0 } else { 0.0 };
    let pad = (rect.width() * 0.04).min(24.0);
    let unit = ((rect.width() - pad) / weight).min(87.0);
    let mut x = rect.left() + pad;
    let mut slot = |part: f32| {
        let cell = Rect::from_min_size(egui::pos2(x, rect.top()), vec2(part * unit, rect.height()));
        x = cell.right();
        cell
    };
    let at_cap = player.population >= player.population_cap;
    let population = cell(
        ui,
        slot(1.35),
        Stat::Population,
        player.population as usize,
        Some(player.population_cap as usize),
        None,
        if at_cap {
            palette::DANGER
        } else {
            top_bar::IVORY
        },
    );
    population.on_hover_ui(|ui| {
        super::tooltip::heading(ui, "Population", None);
        line(
            ui,
            &format!("{} of {}", player.population, player.population_cap),
        );
        if at_cap {
            warning(
                ui,
                "Population cap reached. Advance to the next age, or research \
                     Military at a library, to raise it.",
            );
        }
    });

    if let Some((towns, limit)) = cities {
        cell(
            ui,
            slot(1.0),
            Stat::Cities,
            towns,
            Some(limit),
            None,
            if towns >= limit {
                palette::DANGER
            } else {
                top_bar::IVORY
            },
        )
        .on_hover_ui(|ui| {
            super::tooltip::heading(ui, "Cities", None);
            line(ui, &format!("{towns} of {limit}"));
            if towns >= limit {
                warning(
                    ui,
                    "At the city limit. Civic research at a library raises it.",
                );
            } else {
                line(
                    ui,
                    "Citizens can found a Small City on a clear 5×5 lot inside your borders.",
                );
            }
        });
    }
    let sites = worked_sites(snapshot, player);
    let types = player.rares.len();
    // The gem counts bonuses (as the Prospector goal does). Make the extra
    // sites visible when several deposits supply the same resource.
    let caption = (sites.len() > types).then(|| format!("{} sites", sites.len()));
    let response = cell(
        ui,
        slot(0.75),
        Stat::Rare,
        types,
        None,
        caption.as_deref(),
        if types == 0 {
            top_bar::MUTED
        } else {
            top_bar::IVORY
        },
    );
    if let Some(info) = session.info.as_ref() {
        let details = egui::Popup::from_toggle_button_response(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| rare_list(ui, info, player, &sites, true));
        if details.is_none() {
            response.on_hover_ui(|ui| rare_list(ui, info, player, &sites, false));
        }
    }

    if let Some(info) = goals_info {
        let all = info.goals().len();
        let reached = info
            .goals()
            .iter()
            .filter(|goal| player.goals.contains(&goal.id))
            .count();
        let response = cell(
            ui,
            slot(1.0),
            Stat::Goals,
            reached,
            Some(all),
            None,
            if goals.open {
                palette::GOLD_BRIGHT
            } else {
                top_bar::IVORY
            },
        );
        let flag = response.on_hover_ui(|ui| {
            super::tooltip::heading(ui, "Goals", keys.cap(Action::Goals).as_deref());
            line(ui, &format!("{reached} of {all} reached"));
            line(ui, "Click to toggle the list.");
        });
        if flag.clicked() {
            goals.open = !goals.open;
        }
    }
}

/// Several sites can supply the same rare. Older saves can have several
/// of the player's merchants camped at a single site too.
fn worked_sites(snapshot: &WorldSnapshot, player: &PlayerSnapshot) -> BTreeMap<EntityId, usize> {
    let mut sites = BTreeMap::new();
    if player.rares.is_empty() {
        return sites;
    }
    for camp in snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player.id))
        .filter_map(|e| e.merchant)
        .filter(|m| m.deployed)
    {
        *sites.entry(camp.site).or_default() += 1;
    }
    sites
}

fn rare_list(
    ui: &mut egui::Ui,
    info: &MatchInfo,
    player: &PlayerSnapshot,
    sites: &BTreeMap<EntityId, usize>,
    expanded: bool,
) {
    super::tooltip::heading(ui, "Rare resources", None);
    if player.rares.is_empty() {
        line(
            ui,
            "None yet. Train merchants at a market and right-click a rare resource to set up camp.",
        );
        return;
    }
    let count = |n, word| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    let types = player.rares.len();
    let merchants = sites.values().sum::<usize>();
    line(
        ui,
        &format!(
            "{} · {} · {}",
            count(types, "type"),
            count(sites.len(), "site"),
            count(merchants, "merchant")
        ),
    );
    if merchants > types {
        line(
            ui,
            "Each merchant earns income. Each type grants its bonus once.",
        );
    }

    // Wheel input dismisses an egui tooltip. Keep every name in the
    // hover preview, with a scrollable breakdown on click for long lists.
    let room =
        (ui.ctx().content_rect().height() - top_bar::height(ui.ctx()) - ui.min_size().y - 40.)
            .max(24.);
    let mut rows = Vec::new();
    for &rare in &player.rares {
        let Some(def) = info.rare_def(rare) else {
            continue;
        };
        let held = sites
            .keys()
            .filter(|&&id| info.rare_site(id).is_some_and(|s| s.rare == rare))
            .count();
        let label = if held > 1 {
            format!("{} ({held} sites)", def.name)
        } else {
            def.name.clone()
        };
        let mut job = egui::text::LayoutJob::default();
        job.append(
            &label,
            0.,
            egui::TextFormat::simple(egui::FontId::proportional(14.), palette::GOLD),
        );
        for text in def.effects.iter().filter_map(|e| e.describe()) {
            job.append(
                &format!(" · {text}"),
                0.,
                egui::TextFormat::simple(egui::FontId::proportional(13.), palette::PARCHMENT),
            );
        }
        job.wrap.max_width = ui.available_width();
        let galley = ui.painter().layout_job(job);
        rows.push((label, galley));
    }
    let height = rows
        .iter()
        .map(|(_, g)| g.size().y + ui.spacing().item_spacing.y)
        .sum::<f32>();
    if expanded {
        egui::ScrollArea::vertical()
            .max_height(room)
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                for (_, g) in rows {
                    ui.label(g);
                }
            });
    } else if height <= room {
        for (_, g) in rows {
            ui.label(g);
        }
    } else {
        let names = rows.into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        super::tooltip::line(ui, &names.join(" · "), palette::GOLD);
        line(ui, "Click the gem to see all bonuses.");
    }
}

#[derive(Debug, Clone, Copy, Hash, PartialEq)]
enum Stat {
    Population,
    Cities,
    Rare,
    Goals,
}

fn cell(
    ui: &egui::Ui,
    rect: Rect,
    stat: Stat,
    value: usize,
    limit: Option<usize>,
    caption: Option<&str>,
    colour: Color32,
) -> egui::Response {
    if stat != Stat::Population {
        top_bar::separator(ui, rect);
    }
    let sense = if matches!(stat, Stat::Goals | Stat::Rare) {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, ui.id().with(("limit", stat)), sense);
    let p = ui.painter().with_clip_rect(rect);
    if response.hovered() {
        p.rect_filled(rect.shrink(4.0), 3.0, palette::BUTTON_HOVER);
    }
    let mut row = rect;
    if let Some(text) = caption {
        row.max.y -= 14.;
        p.text(
            rect.center() + vec2(0., 11.),
            egui::Align2::CENTER_CENTER,
            text,
            egui::FontId::proportional(11.),
            top_bar::MUTED,
        );
    }
    let center = row.left_center() + vec2((rect.width() * 0.23).clamp(12.0, 22.0), -1.0);
    let icon = match stat {
        Stat::Population => theme::paint_population_glyph,
        Stat::Cities => theme::paint_city_glyph,
        Stat::Rare => paint_gem,
        Stat::Goals => paint_flag,
    };
    icon(
        &p,
        center,
        if colour == top_bar::IVORY {
            palette::GOLD_BRIGHT
        } else {
            colour
        },
    );
    let mut text = row;
    text.min.x = center.x + 13.0;
    top_bar::count(
        ui,
        text,
        value,
        limit,
        top_bar::CountStyle::Inline(19.0),
        colour,
    );
    response
}

/// A pennant on a pole: the goals' glyph.
fn paint_flag(painter: &egui::Painter, at: egui::Pos2, colour: Color32) {
    let stroke = egui::Stroke::new(1.5_f32, colour);
    painter.line_segment([at + vec2(-5.0, -7.0), at + vec2(-5.0, 7.0)], stroke);
    painter.add(egui::Shape::convex_polygon(
        vec![
            at + vec2(-5.0, -7.0),
            at + vec2(6.0, -3.5),
            at + vec2(-5.0, 0.0),
        ],
        colour.gamma_multiply(0.35),
        stroke,
    ));
}

/// A cut gem: the rare resources' glyph.
fn paint_gem(painter: &egui::Painter, at: egui::Pos2, colour: Color32) {
    let points = vec![
        at + vec2(-7.0, -2.5),
        at + vec2(-3.5, -6.0),
        at + vec2(3.5, -6.0),
        at + vec2(7.0, -2.5),
        at + vec2(0.0, 7.0),
    ];
    painter.add(egui::Shape::convex_polygon(
        points,
        colour.gamma_multiply(0.35),
        egui::Stroke::new(1.5_f32, colour),
    ));
    painter.line_segment(
        [at + vec2(-7.0, -2.5), at + vec2(7.0, -2.5)],
        egui::Stroke::new(1.0_f32, colour),
    );
}

fn line(ui: &mut egui::Ui, text: &str) {
    super::tooltip::line(ui, text, palette::PARCHMENT);
}

fn warning(ui: &mut egui::Ui, text: &str) {
    super::tooltip::line(ui, text, palette::DANGER);
}
