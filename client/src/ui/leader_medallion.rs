//! The chosen leader, in a medallion at the top centre of the screen, over a
//! plaque with their name, and their empire and the age it has reached.
//!
//! Hovering the medallion shows the leader's title, empire, description and
//! bonuses. A quick battle has no chosen leader, so the medallion shows the
//! compass rose. It takes no clicks: a building can be placed under it.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Align2, FontId, Rect, Stroke};
use sim::EmpireData;

use super::theme::{self, palette};
use crate::game_state::GameSetupData;
use crate::input::SelectionState;
use crate::render::ArtAssets;
use crate::session::SimSession;

/// Portrait radius, in logical pixels.
const RADIUS: f32 = 34.0;
const PLAQUE: egui::Vec2 = egui::vec2(250.0, 46.0);
/// The plaque tucks this far up under the medallion.
const OVERLAP: f32 = 8.0;
/// Gap from the top of the screen.
const TOP: f32 = 6.0;
/// The rim around the portrait.
const RIM: f32 = RADIUS + 6.0;
/// Where the plaque ends, from the top of the screen: notices go below it.
pub const BOTTOM: f32 = TOP + 2.0 * RIM + PLAQUE.y - OVERLAP;

pub fn ui_leader_medallion(
    mut contexts: EguiContexts,
    setup: Res<GameSetupData>,
    empire_data: Res<EmpireData>,
    art: Option<Res<ArtAssets>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    state: Res<State<crate::game_state::GameState>>,
) {
    let in_game = *state.get() == crate::game_state::GameState::InGame;
    let chosen = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empire_data.get_leader(&setup.leader));
    // "British Empire · Classical Age"
    let empire = setup
        .player_setup
        .as_ref()
        .and_then(|setup| empire_data.get_empire(&setup.empire))
        .map(|empire| empire.name.clone());
    let age = session
        .current
        .as_ref()
        .and_then(|snapshot| {
            snapshot
                .players
                .iter()
                .find(|player| player.id == selection.active_player)
        })
        .and_then(|player| {
            let tree = session.info.as_ref()?.tech_tree();
            Some(tree.get_age(&player.current_age.0)?.name.clone())
        });
    let standing = match (empire, age) {
        (Some(empire), Some(age)) => Some(format!("{empire} · {age}")),
        (empire, age) => empire.or(age),
    };
    let texture = chosen
        .and_then(|(_, leader)| art.as_ref()?.leader_portrait(&leader.id))
        .map(|image| contexts.add_image(EguiTextureHandle::Strong(image)));
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    let rim = RIM;
    let size = vec2(PLAQUE.x, BOTTOM - TOP);
    theme::map_label("leader_medallion")
        .anchor(Align2::CENTER_TOP, [0.0, TOP])
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
            let center = pos2(rect.center().x, rect.top() + rim);
            // The area takes no pointer input, so hovering is worked out
            // from where the pointer is: over the medallion, while the match
            // runs, with nothing that does take the pointer in between (the
            // pause menu's scrim, a panel).
            let hovered = in_game
                && !ui.ctx().is_pointer_over_area()
                && ui
                    .ctx()
                    .pointer_hover_pos()
                    .is_some_and(|pointer| pointer.distance(center) <= rim);
            let painter = ui.painter();

            // Name plaque first, so the medallion overlaps its top edge.
            let plaque = Rect::from_min_size(pos2(rect.left(), rect.bottom() - PLAQUE.y), PLAQUE);
            painter.rect(
                plaque,
                3.0,
                palette::HUD,
                Stroke::new(1.0_f32, palette::GOLD_DIM),
                egui::StrokeKind::Inside,
            );
            theme::paint_hud_ornaments(painter, plaque);
            let name = chosen.map_or("Skirmish", |(_, leader)| leader.name.as_str());
            let subtitle = standing.as_deref().unwrap_or("Quick Battle");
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

            theme::paint_medallion(painter, center, RADIUS, texture, hovered);

            if let (true, Some((empire, leader))) = (hovered, chosen) {
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    ui.layer_id(),
                    egui::Id::new("leader_medallion_tooltip"),
                    egui::PopupAnchor::Pointer,
                )
                .gap(12.0)
                .show(|ui| {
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
