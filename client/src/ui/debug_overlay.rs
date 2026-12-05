//! Small debug readout: sim tick versus render interpolation, and how much
//! texture memory the loaded art takes.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::{egui, EguiContexts};

use crate::camera::{CameraState, MainCamera};
use crate::fog::FogOfWar;
use crate::presentation::SimVisual;
use crate::render::{ArtAssets, AutoScale};
use crate::session::SimSession;
use crate::settings::{RenderScale, Settings};

pub fn ui_debug_overlay(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    camera: Query<(&Transform, &CameraState), With<MainCamera>>,
    map_camera: Query<&Camera, With<crate::render::MapCamera>>,
    (settings, auto, windows): (
        Res<Settings>,
        Res<AutoScale>,
        Query<&Window, With<PrimaryWindow>>,
    ),
    visuals: Query<Entity, With<SimVisual>>,
    fog: Option<ResMut<FogOfWar>>,
    (art, images): (Option<Res<ArtAssets>>, Res<Assets<Image>>),
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    egui::Window::new("Debug")
        .anchor(
            egui::Align2::RIGHT_TOP,
            [-10.0 - super::fullscreen::corner_room(), 10.0],
        )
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
            // Only while the map is drawn with fewer pixels than the
            // window has (`Settings::render_scale`).
            let picture = map_camera.single().ok();
            if let Some(size) = picture.and_then(Camera::physical_target_size) {
                ui.label(format!("Map drawn at {} x {}", size.x, size.y));
            }
            if settings.render_scale == RenderScale::Auto {
                if let Ok(window) = windows.single() {
                    ui.label(auto.readout(window.scale_factor()));
                }
            }
            if let Some(art) = art {
                art_memory(ui, &art, &images);
            }
        });
}

/// Texture memory of the art loaded, by kind: what the loading rules in
/// `render::ArtAssets` are measured by.
fn art_memory(ui: &mut egui::Ui, art: &ArtAssets, images: &Assets<Image>) {
    const MB: f64 = 1024.0 * 1024.0;
    let rows = art.memory(images);
    let total: u64 = rows.iter().map(|row| row.bytes).sum();
    egui::CollapsingHeader::new(format!("Textures {:.0} MB", total as f64 / MB))
        .id_salt("art_memory")
        .show(ui, |ui| {
            for row in rows.iter().filter(|row| row.images > 0) {
                ui.label(format!(
                    "{} {:.0} MB ({} images)",
                    row.label,
                    row.bytes as f64 / MB,
                    row.images
                ));
            }
        });
}
