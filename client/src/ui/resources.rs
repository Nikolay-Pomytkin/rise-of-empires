//! Resource cells along the left of the top bar.
use bevy_egui::egui::{self, pos2, vec2, FontId, Rect};
use shared::{BuildingType, PlayerSnapshot, ResourceType};

use super::{
    theme::{self, palette},
    top_bar,
};
use crate::session::SimSession;

pub(super) fn show(ui: &egui::Ui, rect: Rect, session: &SimSession, player: &PlayerSnapshot) {
    let resources = &player.resources;
    // Show oil from the age that allows wells or as soon as some is held.
    let oil_shown = resources.oil > 0
        || session.info.as_ref().is_some_and(|info| {
            info.building_def(BuildingType::OilWell)
                .and_then(|def| def.required_age.as_deref())
                .is_none_or(|age| info.tech_tree().age_reached(&player.current_age.0, age))
        });
    let items = ResourceType::ALL
        .into_iter()
        .filter(|&r| r != ResourceType::Oil || oil_shown);
    let width = rect.width() / items.clone().count() as f32;
    // The buildings that raise each resource's storage, for the tooltip:
    // "Granary +300, City +500".
    let storehouses = |resource: ResourceType| -> String {
        let Some(info) = session.info.as_ref() else {
            return String::new();
        };
        let mut defs: Vec<_> = BuildingType::ALL
            .into_iter()
            .filter_map(|b| info.building_def(b))
            .filter(|def| def.storage.get(resource) > 0)
            .collect();
        // The resource's own storehouse before the town center.
        defs.sort_by_key(|def| def.building_type == BuildingType::TownCenter);
        let mut parts: Vec<String> = defs
            .iter()
            .map(|def| {
                let name = if def.building_type == BuildingType::TownCenter {
                    "City"
                } else {
                    &def.name
                };
                format!("{name} +{}", def.storage.get(resource))
            })
            .collect();
        parts.push("Commerce research".to_owned());
        parts.join(", ")
    };

    for (index, resource) in items.enumerate() {
        let cell = Rect::from_min_size(
            rect.min + vec2(index as f32 * width, 0.0),
            vec2(width, rect.height()),
        );
        if index > 0 {
            top_bar::separator(ui, cell);
        }
        let response = ui.interact(cell, ui.id().with(resource), egui::Sense::hover());
        let amount = resources.get(resource);
        let limit = player.storage.get(resource);
        let rate = player.income.get(resource);
        let full = amount >= limit;
        let colour = if full {
            palette::DANGER
        } else {
            top_bar::IVORY
        };
        let painter = ui.painter().with_clip_rect(cell);
        if response.hovered() {
            painter.rect_filled(cell.shrink(4.0), 3.0, palette::BUTTON_HOVER);
        }
        let big = width >= 116.0;
        let narrow = width < 94.0;
        let icon_x = cell.left() + if big { 23.0 } else { 12.0 };
        let left = icon_x + if big { 19.0 } else { 12.0 };
        let mid = cell.center().y;
        let icon = pos2(icon_x, mid - if narrow { 7.0 } else { 1.0 });
        let scale = if big { 1.34 } else { 1.0 };
        if resource == ResourceType::Oil {
            // The dark drop needs a light backing on navy.
            painter.circle_filled(icon, 9.0 * scale, top_bar::MUTED);
        }
        theme::paint_resource_glyph_scaled(&painter, icon, resource, scale);
        let bounds =
            Rect::from_min_max(pos2(left, mid - 23.0), pos2(cell.right() - 2.0, mid + 5.0));
        top_bar::count(
            ui,
            bounds,
            amount as usize,
            Some(limit as usize),
            if narrow {
                top_bar::CountStyle::Stacked
            } else {
                top_bar::CountStyle::Inline(if big { 20.0 } else { 17.0 })
            },
            colour,
        );
        // Even a four-digit income must fit with the units. Use the full
        // cell width below the icon in narrow cells.
        let rate_text = format!("+{rate}/min");
        let font = FontId::proportional(if big { 13.0 } else { 11.0 });
        let ink = if rate > 0 {
            palette::BONUS
        } else {
            top_bar::MUTED
        };
        let line = painter.layout_no_wrap(rate_text, font, ink);
        let x = if narrow {
            cell.center().x - line.size().x * 0.5
        } else {
            left
        };
        let y = mid + if narrow { 13.0 } else { 11.0 };
        painter.galley(pos2(x, y - line.size().y * 0.5), line, ink);
        response.on_hover_ui(|ui| {
            let more = storehouses(resource);
            super::tooltip::heading(ui, resource_name(resource), None);
            tooltip_line(ui, &format!("{amount} stored of {limit}"));
            tooltip_line(ui, &format!("+{rate} per minute"));
            if let Some(bonus) = session
                .runtime
                .as_ref()
                .and_then(|runtime| runtime.encounter())
                .and_then(|battle| battle.supplies_for(player.id))
                .map(|rates| rates.get(resource))
                .filter(|&bonus| bonus > 0)
            {
                super::tooltip::line(
                    ui,
                    &format!("Includes +{bonus}/min from your provinces"),
                    palette::BONUS,
                );
            }
            if full {
                super::tooltip::line(
                    ui,
                    "Storage full. Excess production is lost.",
                    palette::DANGER,
                );
            }
            if !more.is_empty() {
                tooltip_line(ui, &format!("Store more with: {more}"));
            }
        });
    }
}

fn resource_name(resource: ResourceType) -> &'static str {
    match resource {
        ResourceType::Food => "Food",
        ResourceType::Wood => "Wood",
        ResourceType::Stone => "Stone",
        ResourceType::Gold => "Gold",
        ResourceType::Knowledge => "Knowledge",
        ResourceType::Oil => "Oil",
    }
}

fn tooltip_line(ui: &mut egui::Ui, text: &str) {
    super::tooltip::line(ui, text, palette::PARCHMENT);
}
