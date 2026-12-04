//! Workers over capacity ("3 / 6") floating above each selected workplace,
//! and the one under the cursor.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2};

use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::presentation::VisualMap;
use crate::session::SimSession;
use crate::settings::Settings;

/// Gap between the health bar and the label, in world px.
const ABOVE_BAR: f32 = 8.0;

pub fn ui_workplace_labels(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    input: Res<crate::input::InputState>,
    settings: Res<Settings>,
    visuals: Res<VisualMap>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    for entity in snapshot.entities.iter().filter(|e| {
        (selection.selected.contains(&e.id) || input.hovered == Some(e.id))
            && e.construction.is_none()
    }) {
        let Some(workplace) = &entity.workplace else {
            continue;
        };
        let Some(bar) = visuals.bar_height(entity.id) else {
            continue;
        };
        let ground = grid_to_screen(entity.position[0], entity.position[2]);
        let world = Vec3::new(ground.x, ground.y + bar + ABOVE_BAR, 0.0);
        let Ok(viewport) = camera.world_to_viewport(camera_transform, world) else {
            continue;
        };
        // Viewport px are logical pixels; egui points are those over the
        // interface size.
        let at = viewport / settings.ui_scale.max(0.1);
        let full = workplace.workers >= workplace.slots;
        egui::Area::new(egui::Id::new(("workplace_label", entity.id.0)))
            .order(egui::Order::Background)
            .interactable(false)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(at.x, at.y))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::HUD)
                    .stroke(egui::Stroke::new(1.0_f32, palette::GOLD_DIM))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(12.0, 14.0), egui::Sense::hover());
                            theme::paint_population_glyph(
                                ui.painter(),
                                rect.center(),
                                palette::PARCHMENT,
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} / {}",
                                    workplace.workers, workplace.slots
                                ))
                                .size(13.0)
                                .color(if full {
                                    palette::GOLD_BRIGHT
                                } else {
                                    palette::PARCHMENT
                                }),
                            );
                        });
                    });
            });
    }
}
