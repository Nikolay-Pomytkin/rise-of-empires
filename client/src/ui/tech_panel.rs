//! Age / tech summary from the player snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::palette;
use crate::input::SelectionState;
use crate::session::SimSession;

#[derive(Resource, Default)]
pub struct TechPanelState {
    /// Whether the window above the command bar is showing.
    pub open: bool,
}

pub fn ui_tech_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut panel: ResMut<TechPanelState>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Some(player) = snapshot
        .players
        .iter()
        .find(|player| player.id == selection.active_player)
    else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    if !panel.open {
        return;
    }
    let mut open = true;
    egui::Window::new("Technologies")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(
            egui::Align2::LEFT_BOTTOM,
            [12.0, -(super::BAR_HEIGHT + 12.0)],
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(palette::PARCHMENT_DIM, "Age");
                ui.colored_label(palette::GOLD, title_case(&player.current_age.0));
            });
            if player.researched_techs.is_empty() {
                ui.colored_label(palette::PARCHMENT_DIM, "No technologies researched yet.");
            } else {
                for tech in &player.researched_techs {
                    ui.colored_label(palette::BONUS, tech);
                }
            }
        });
    panel.open = open;
}

/// "dark_age" -> "Dark Age".
fn title_case(id: &str) -> String {
    id.split('_')
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}
