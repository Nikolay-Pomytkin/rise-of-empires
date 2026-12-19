//! The portrait and title set into the Crown strip.
use bevy_egui::egui::{self, pos2, Color32, FontId, Rect, Stroke, StrokeKind};
use shared::{EmpireDef, LeaderDef};

use super::theme::{self, palette};
use super::top_bar::MUTED;

pub(super) fn show(
    ui: &egui::Ui,
    plaque: Rect,
    chosen: Option<(&EmpireDef, &LeaderDef)>,
    empire: Option<&str>,
    age: Option<&str>,
    texture: Option<egui::TextureId>,
) {
    let response = ui.interact(plaque, ui.id().with("leader"), egui::Sense::hover());
    let painter = ui.painter();
    let compact = plaque.height() < 60.0;
    let corners = if compact { 0 } else { 17 };
    let rounding = egui::CornerRadius {
        sw: corners,
        se: corners,
        ..Default::default()
    };
    let mut edge = plaque.shrink(1.0);
    if !compact {
        edge.min.y -= 6.0; // Flush with the top of the window.
    }
    painter.rect(
        edge,
        rounding,
        palette::INK_DEEP,
        Stroke::new(1.2_f32, palette::GOLD),
        StrokeKind::Inside,
    );
    painter.rect(
        edge.shrink(3.0),
        rounding,
        Color32::from_rgb(20, 44, 66),
        Stroke::new(1.0_f32, palette::GOLD_DIM),
        StrokeKind::Inside,
    );
    if !compact {
        for x in [plaque.left() + 24.0, plaque.right() - 24.0] {
            theme::paint_diamond(painter, pos2(x, plaque.bottom() - 4.0), 5.5, palette::GOLD);
        }
    }
    let radius = if compact {
        13.0
    } else if plaque.width() < 250.0 {
        21.0
    } else {
        26.0
    };
    let name = chosen.map_or("Skirmish", |(_, leader)| leader.name.as_str());
    let subtitle = match (empire, age) {
        (Some(empire), Some(age)) => format!("{empire} · {age}"),
        _ => empire.or(age).unwrap_or("Quick Battle").to_owned(),
    };
    let center = plaque.center();
    let portrait = if plaque.width() < 130.0 {
        center
    } else {
        let x = plaque.left() + radius + if compact { 17.0 } else { 21.0 };
        let left = x + radius + if compact { 14.0 } else { 19.0 };
        let space = plaque.right() - left - 10.0;
        let title_size = if compact || space < 170.0 { 15.0 } else { 19.0 };
        let title =
            theme::display_galley_within(ui, name, title_size, 0.5, palette::GOLD_BRIGHT, space);
        painter.galley(
            pos2(left, center.y - title.size().y + 2.0),
            title,
            palette::GOLD_BRIGHT,
        );
        let sub = painter.layout_no_wrap(
            subtitle.clone(),
            FontId::proportional(if space < 200.0 { 12.0 } else { 14.0 }),
            MUTED,
        );
        // Keep the age legible if a full empire name no longer fits.
        let sub = if sub.size().x <= space {
            sub
        } else {
            painter.layout_no_wrap(
                age.unwrap_or("Quick Battle").to_owned(),
                FontId::proportional(11.5),
                MUTED,
            )
        };
        if sub.size().x <= space {
            painter.galley(pos2(left, center.y + 3.0), sub, MUTED);
        }
        pos2(x, center.y)
    };
    theme::paint_medallion(painter, portrait, radius, texture, response.hovered());

    response.on_hover_ui(|ui| {
        let Some((empire, leader)) = chosen else {
            ui.label(format!("{name} · {subtitle}"));
            return;
        };
        ui.set_max_width(280.0);
        ui.label(
            egui::RichText::new(format!("{} {}", leader.name, leader.title))
                .color(palette::GOLD_BRIGHT)
                .strong(),
        );
        ui.label(
            egui::RichText::new(subtitle)
                .color(palette::PARCHMENT_DIM)
                .size(11.5),
        );
        ui.add_space(4.0);
        ui.label(egui::RichText::new(&leader.description).color(palette::PARCHMENT));
        for line in empire_bonus_lines(empire)
            .into_iter()
            .chain(bonus_lines(leader))
        {
            ui.label(egui::RichText::new(line).color(palette::BONUS).size(12.0));
        }
    });
}

/// One line per bonus the empire gives its players, and what it adds to
/// their starting stock.
pub(super) fn empire_bonus_lines(empire: &shared::EmpireDef) -> Vec<String> {
    let mut lines: Vec<String> = empire
        .effects
        .iter()
        .filter_map(shared::Effect::describe)
        .collect();
    let extra: Vec<String> = shared::ResourceType::ALL
        .into_iter()
        .filter(|&resource| empire.starting_resources.get(resource) > 0)
        .map(|resource| {
            format!(
                "{} {}",
                empire.starting_resources.get(resource),
                resource.word()
            )
        })
        .collect();
    if !extra.is_empty() {
        lines.push(format!("+{} to start", extra.join(" and +")));
    }
    lines
}

/// One line per bonus the leader gives, for the card and the medallion.
pub(super) fn bonus_lines(leader: &LeaderDef) -> Vec<String> {
    leader
        .effects
        .iter()
        .filter_map(shared::Effect::describe)
        .collect()
}
