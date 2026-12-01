//! The chosen leader, in a medallion at the top centre of the screen.
//!
//! Hovering shows the leader's empire, description and bonuses. A quick
//! battle has no chosen leader, so the medallion shows the compass rose.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Align2, FontId, Rect, Stroke};
use sim::EmpireData;

use super::theme::{self, palette};
use crate::game_state::GameSetupData;
use crate::render::ArtAssets;

/// Portrait radius, in logical pixels.
const RADIUS: f32 = 34.0;
const PLAQUE: egui::Vec2 = egui::vec2(210.0, 46.0);
/// The plaque tucks this far up under the medallion.
const OVERLAP: f32 = 8.0;

pub fn ui_leader_medallion(
    mut contexts: EguiContexts,
    setup: Res<GameSetupData>,
    empire_data: Res<EmpireData>,
    art: Option<Res<ArtAssets>>,
) {
    let chosen = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empire_data.get_leader(&setup.leader));
    let texture = chosen
        .and_then(|(_, leader)| art.as_ref()?.leader_portrait(&leader.id))
        .map(|image| contexts.add_image(EguiTextureHandle::Strong(image)));
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    let rim = RADIUS + 6.0;
    let size = vec2(PLAQUE.x, 2.0 * rim + PLAQUE.y - OVERLAP);
    egui::Area::new(egui::Id::new("leader_medallion"))
        .anchor(Align2::CENTER_TOP, [0.0, 6.0])
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
            let center = pos2(rect.center().x, rect.top() + rim);
            let painter = ui.painter();

            // Name plaque first, so the medallion overlaps its top edge.
            let plaque = Rect::from_min_size(pos2(rect.left(), rect.bottom() - PLAQUE.y), PLAQUE);
            painter.rect(
                plaque,
                3.0,
                palette::HUD,
                Stroke::new(1.0, palette::GOLD_DIM),
                egui::StrokeKind::Inside,
            );
            theme::paint_hud_ornaments(painter, plaque);
            let (name, subtitle) = match chosen {
                Some((_, leader)) => (leader.name.as_str(), leader.title.as_str()),
                None => ("Skirmish", "Quick Battle"),
            };
            let galley = theme::display_galley(ui, name, 15.0, 1.0, palette::GOLD_BRIGHT);
            painter.galley(
                pos2(
                    plaque.center().x - galley.size().x / 2.0,
                    plaque.top() + OVERLAP + 3.0,
                ),
                galley,
                palette::GOLD_BRIGHT,
            );
            painter.text(
                pos2(plaque.center().x, plaque.bottom() - 5.0),
                Align2::CENTER_BOTTOM,
                subtitle,
                FontId::proportional(11.0),
                palette::PARCHMENT_DIM,
            );

            theme::paint_medallion(painter, center, RADIUS, texture, response.hovered());

            if let Some((empire, leader)) = chosen {
                response.on_hover_ui(|ui| {
                    ui.set_max_width(280.0);
                    ui.label(
                        egui::RichText::new(format!("{} {}", leader.name, leader.title))
                            .color(palette::GOLD_BRIGHT)
                            .strong(),
                    );
                    ui.label(
                        egui::RichText::new(&empire.name)
                            .color(palette::PARCHMENT_DIM)
                            .size(11.5),
                    );
                    ui.add_space(4.0);
                    ui.label(egui::RichText::new(&leader.description).color(palette::PARCHMENT));
                    for line in super::leader_select::bonus_lines(leader) {
                        ui.label(egui::RichText::new(line).color(palette::BONUS).size(12.0));
                    }
                    for line in &leader.passive_traits {
                        ui.label(
                            egui::RichText::new(line.to_string())
                                .color(palette::BONUS)
                                .size(12.0),
                        );
                    }
                });
            }
        });
}
