//! One plaque above a hovered building. Selected workplaces keep their
//! compact staffing count when the pointer moves away.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2};
use shared::{BuildingType, EntitySnapshot, EntityType, WorkplaceState};

use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::input::SelectionState;
use crate::presentation::{SimVisual, VisualMap};
use crate::session::{MatchInfo, SimSession};
use crate::settings::Settings;

/// Gap between the health bar and the label, in world px.
const ABOVE_BAR: f32 = 8.0;

struct Plaque<'a> {
    name: Option<&'a str>,
    staffing: Option<&'a WorkplaceState>,
}

fn plaque<'a>(
    info: &'a MatchInfo,
    entity: &'a EntitySnapshot,
    revealed: bool,
    hovered: bool,
    selected: bool,
) -> Option<Plaque<'a>> {
    let EntityType::Building(kind) = entity.entity_type else {
        return None;
    };
    if !revealed || !(hovered || selected) {
        return None;
    }
    let name = if !hovered {
        None
    } else if kind == BuildingType::TownCenter {
        Some(info.city_size(entity.id, entity.owner).name())
    } else {
        info.building_def(kind).map(|def| def.name.as_str())
    };
    let staffing = entity
        .workplace
        .as_ref()
        .filter(|_| entity.construction.is_none());
    (name.is_some() || staffing.is_some()).then_some(Plaque { name, staffing })
}

pub fn ui_workplace_labels(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    input: Res<crate::input::InputState>,
    settings: Res<Settings>,
    visuals: Res<VisualMap>,
    sprites: Query<(&SimVisual, &Transform)>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let (Some(snapshot), Some(info)) = (&session.current, &session.info) else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    for entity in &snapshot.entities {
        if !matches!(entity.entity_type, EntityType::Building(_)) {
            continue;
        }
        let hovered = input.hovered == Some(entity.id);
        let selected = selection.selected.contains(&entity.id);
        if !hovered && !(selected && entity.workplace.is_some()) {
            continue;
        }
        let Some(root) = visuals.root(entity.id) else {
            continue;
        };
        let Ok((visual, transform)) = sprites.get(root) else {
            continue;
        };
        let Some(label) = plaque(info, entity, visual.revealed, hovered, selected) else {
            continue;
        };
        let Some(bar) = visuals.bar_height(entity.id) else {
            continue;
        };
        let ground = transform.translation;
        let world = Vec3::new(ground.x, ground.y + bar + ABOVE_BAR, 0.0);
        let Ok(viewport) = camera.world_to_viewport(camera_transform, world) else {
            continue;
        };
        let at = viewport / settings.ui_scale.max(0.1);
        theme::map_label(("building_label", entity.id.0, hovered))
            .order(egui::Order::Background)
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos2(at.x, at.y))
            .constrain(hovered)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::HUD)
                    .stroke(egui::Stroke::new(1.0_f32, palette::GOLD_DIM))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| paint_label(ui, label));
                    });
            });
    }
}

fn paint_label(ui: &mut egui::Ui, label: Plaque) {
    ui.spacing_mut().item_spacing.x = 4.0;
    if let Some(name) = label.name {
        let text = theme::display_galley(ui, name, 14.0, 0.4, palette::PARCHMENT);
        let (rect, _) = ui.allocate_exact_size(text.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, text, palette::PARCHMENT);
    }
    let Some(work) = label.staffing else { return };
    if label.name.is_some() {
        let (divider, _) = ui.allocate_exact_size(vec2(7., 12.), egui::Sense::hover());
        ui.painter().vline(
            divider.center().x,
            divider.y_range(),
            egui::Stroke::new(1., palette::GOLD_DIM),
        );
    }
    let (rect, _) = ui.allocate_exact_size(vec2(12.0, 14.0), egui::Sense::hover());
    theme::paint_population_glyph(ui.painter(), rect.center(), palette::PARCHMENT);
    let colour = if work.workers >= work.slots {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    ui.label(
        egui::RichText::new(format!("{} / {}", work.workers, work.slots))
            .size(13.0)
            .color(colour),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_piece;
    use shared::{EntityId, PlayerId, ResourceType, UnitType};

    #[test]
    fn hovering_adds_the_type_to_the_existing_count_and_works_during_construction() {
        let info = MatchInfo::new(1, &default(), default());
        let mut farm = scene_piece(
            EntityId(1),
            PlayerId(1),
            EntityType::Building(BuildingType::Farm),
            0.,
            0.,
        );
        farm.workplace = Some(WorkplaceState {
            workers: 2,
            slots: 2,
            resource: ResourceType::Food,
            city_boost: 0,
            nodes: vec![],
        });
        for selected in [false, true] {
            let label = plaque(&info, &farm, true, true, selected).unwrap();
            assert_eq!(label.name, Some("Farm"));
            assert_eq!(label.staffing, farm.workplace.as_ref());
        }
        let compact = plaque(&info, &farm, true, false, true).unwrap();
        assert_eq!(compact.name, None);
        assert!(compact.staffing.is_some());
        assert!(plaque(&info, &farm, true, false, false).is_none());
        assert!(plaque(&info, &farm, false, true, true).is_none());
        farm.construction = Some(0.50);
        let building = plaque(&info, &farm, true, true, false).unwrap();
        assert_eq!(building.name, Some("Farm"));
        assert!(building.staffing.is_none());
        assert!(plaque(&info, &farm, true, false, true).is_none());
    }

    #[test]
    fn all_building_types_are_named_on_hover_and_units_are_ignored() {
        let info = MatchInfo::new(1, &default(), default());
        for kind in BuildingType::ALL.iter().copied() {
            let b = scene_piece(EntityId(1), PlayerId(2), EntityType::Building(kind), 0., 0.);
            let label = plaque(&info, &b, true, true, false).unwrap();
            assert_eq!(
                label.name,
                Some(info.building_def(kind).unwrap().name.as_str())
            );
            assert!(plaque(&info, &b, true, false, true).is_none());
        }
        let unit = scene_piece(
            EntityId(2),
            PlayerId(1),
            EntityType::Unit(UnitType::Citizen),
            0.,
            0.,
        );
        assert!(plaque(&info, &unit, true, true, true).is_none());
    }
}
