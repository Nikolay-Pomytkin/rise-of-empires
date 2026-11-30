//! Age / tech summary from the player snapshot.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use crate::input::SelectionState;
use crate::session::SimSession;

#[derive(Resource, Default)]
pub struct TechPanelState {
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

    egui::Window::new("Technologies")
        .default_open(panel.open)
        .anchor(egui::Align2::LEFT_BOTTOM, [10.0, -80.0])
        .show(ctx, |ui| {
            ui.checkbox(&mut panel.open, "Start open next time");
            ui.label(format!("Age: {}", player.current_age.0));
            if player.researched_techs.is_empty() {
                ui.label("No technologies researched.");
            } else {
                for tech in &player.researched_techs {
                    ui.label(tech);
                }
            }
        });
}
