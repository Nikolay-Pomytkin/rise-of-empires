//! Small debug readout: sim tick versus render interpolation.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::presentation::SimVisual;
use crate::session::SimSession;

pub fn ui_debug_overlay(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    camera: Query<(&Transform, &CameraState), With<MainCamera>>,
    visuals: Query<Entity, With<SimVisual>>,
    fog: Option<ResMut<FogOfWar>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    egui::Window::new("Debug")
        .anchor(egui::Align2::RIGHT_TOP, [-10.0, 10.0])
        .default_open(false)
        .show(ctx, |ui| {
            // With the map and opponent settings, the seed is enough to
            // play this match again.
            ui.label(format!("Seed {}", session.seed));
            ui.label(format!(
                "Tick {} / {} Hz",
                session.tick(),
                session.tick_rate
            ));
            ui.label(format!("Interp alpha {:.2}", session.alpha));
            ui.label(format!(
                "Snapshot entities {}",
                session
                    .current
                    .as_ref()
                    .map(|snapshot| snapshot.entities.len())
                    .unwrap_or(0)
            ));
            ui.label(format!("Visuals {}", visuals.iter().count()));
            if let Some(mut fog) = fog {
                let mut reveal = fog.reveal_all;
                if ui.checkbox(&mut reveal, "Reveal map (no fog)").changed() {
                    fog.reveal_all = reveal;
                }
            }
            if let Ok((transform, state)) = camera.single() {
                ui.label(format!(
                    "Camera ({:.0}, {:.0}) zoom {:.2}",
                    transform.translation.x, transform.translation.y, state.zoom
                ));
            }
        });
}
