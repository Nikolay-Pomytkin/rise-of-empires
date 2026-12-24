//! Each city's name on the map: a plaque under the front corner of its town
//! center, with a star in its owner's colour. Your own cities are always
//! labelled; another player's only where the fog lets you see the town
//! center. The labels take no clicks (`theme::map_label`).

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, Pos2, Rect, Stroke};
use shared::{BuildingType, EntityType};

use super::theme::{self, palette};
use crate::camera::MainCamera;
use crate::cities::CityNames;
use crate::fog::FogOfWar;
use crate::input::SelectionState;
use crate::iso::grid_to_screen;
use crate::render::team_rgb;
use crate::session::SimSession;
use crate::settings::Settings;

/// Gap between the town center's front corner and the plaque, in points.
const BELOW_CORNER: f32 = 4.0;
/// A plaque hangs from a point at the middle of its top edge, and no name is
/// this long: with that point further off the screen, none of it shows.
const AWAY: f32 = 200.0;

#[allow(clippy::too_many_arguments)]
pub fn ui_city_labels(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    names: Res<CityNames>,
    selection: Res<SelectionState>,
    fog: Option<Res<FogOfWar>>,
    settings: Res<Settings>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
) {
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let Ok((camera, camera_transform)) = camera.single() else {
        return;
    };
    let half = info
        .building_def(BuildingType::TownCenter)
        .map_or(2.5, |def| def.footprint as f32 / 2.0);
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    for entity in snapshot.entities.iter().filter(|e| {
        e.entity_type == EntityType::Building(BuildingType::TownCenter) && e.construction.is_none()
    }) {
        let Some(name) = names.of(entity.id) else {
            continue;
        };
        let (x, z) = (entity.position[0], entity.position[2]);
        let seen = fog
            .as_deref()
            .is_none_or(|fog| fog.shows(selection.active_player, entity.owner, x, z));
        if !seen {
            continue;
        }
        // The footprint's front corner: the lowest point on screen.
        let corner = grid_to_screen(x - half, z - half);
        let Ok(viewport) =
            camera.world_to_viewport(camera_transform, Vec3::new(corner.x, corner.y, 0.0))
        else {
            continue;
        };
        let at = viewport / settings.ui_scale.max(0.1);
        let at = pos2(at.x, at.y + BELOW_CORNER);
        // Eight empires have dozens of cities, and a screen two or three.
        if !could_show(ctx.viewport_rect(), at) {
            continue;
        }
        let [r, g, b] = team_rgb(entity.owner);
        let team = Color32::from_rgb(r, g, b);
        theme::map_label(("city_label", entity.id.0))
            .order(egui::Order::Background)
            .pivot(Align2::CENTER_TOP)
            .fixed_pos(at)
            // Off the screen with its town, not pushed in at the edge, and
            // back at once.
            .constrain(false)
            .fade_in(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(palette::HUD)
                    .stroke(Stroke::new(1.0_f32, palette::GOLD_DIM))
                    .corner_radius(3.0)
                    .inner_margin(egui::Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (rect, _) =
                                ui.allocate_exact_size(vec2(14.0, 16.0), egui::Sense::hover());
                            paint_star(ui.painter(), rect.center(), 6.5, team);
                            let galley =
                                theme::display_galley(ui, name, 14.0, 0.5, palette::GOLD_BRIGHT);
                            let (rect, _) =
                                ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                            ui.painter().galley(rect.min, galley, palette::GOLD_BRIGHT);
                        });
                    });
            });
    }
}

/// Whether a plaque that hangs from `at` can reach into the screen.
fn could_show(screen: Rect, at: Pos2) -> bool {
    screen.expand(AWAY).contains(at)
}

/// A five-pointed star of outer radius `r`, filled with `color` and edged
/// dark: a spike per point over a pentagon at its heart (egui fills only
/// convex shapes).
fn paint_star(painter: &egui::Painter, center: Pos2, r: f32, color: Color32) {
    let point = |k: usize, radius: f32| {
        let angle = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 5.0;
        center + vec2(angle.cos(), angle.sin()) * radius
    };
    let inner = r * 0.42;
    let outline: Vec<Pos2> = (0..10)
        .map(|k| point(k, if k % 2 == 0 { r } else { inner }))
        .collect();
    let heart: Vec<Pos2> = (0..5).map(|k| outline[2 * k + 1]).collect();
    painter.add(egui::Shape::convex_polygon(heart, color, Stroke::NONE));
    for k in 0..5 {
        let spike = vec![
            outline[(2 * k + 9) % 10],
            outline[2 * k],
            outline[2 * k + 1],
        ];
        painter.add(egui::Shape::convex_polygon(spike, color, Stroke::NONE));
    }
    painter.add(egui::Shape::closed_line(
        outline,
        Stroke::new(1.0_f32, Color32::from_black_alpha(170)),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// The game's display font, as `theme::install_menu_fonts` has it.
    fn with_the_games_fonts() -> egui::Context {
        let mut fonts = egui::FontDefinitions::default();
        let cinzel = include_bytes!("../../assets/fonts/Cinzel.ttf");
        fonts.font_data.insert(
            "cinzel".to_owned(),
            Arc::new(egui::FontData::from_static(cinzel)),
        );
        let family = vec!["cinzel".to_owned()];
        fonts.families.insert(theme::display_family(), family);
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        // New fonts are there from the next pass on.
        ctx.begin_pass(egui::RawInput::default());
        ctx.end_pass().drop_without_applying_deltas();
        ctx
    }

    #[test]
    fn a_plaque_is_left_out_only_when_none_of_it_could_show() {
        let ctx = with_the_games_fonts();
        let empires = sim::load_empire_data();
        let names = empires
            .all_empires()
            .into_iter()
            .flat_map(|empire| empire.capitals.iter().chain(&empire.cities));
        let mut widest = 0.0_f32;
        ctx.begin_pass(egui::RawInput::default());
        egui::Area::new(egui::Id::new("names")).show(&ctx, |ui| {
            for name in names {
                let galley = theme::display_galley(ui, name, 14.0, 0.5, Color32::WHITE);
                // The star and the space round both.
                widest = widest.max(galley.size().x + 14.0 + 5.0 + 2.0 * 7.0 + 2.0);
            }
        });
        ctx.end_pass().drop_without_applying_deltas();
        assert!(widest > 100.0 && widest / 2.0 < AWAY, "{widest}");

        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0));
        let half = widest / 2.0;
        for at in [
            pos2(700.0, 400.0),
            pos2(-half, 400.0),
            pos2(1440.0 + half, 400.0),
            pos2(700.0, -24.0),
            pos2(700.0, 900.0),
        ] {
            assert!(could_show(screen, at), "{at}");
        }
        for at in [pos2(-300.0, 400.0), pos2(700.0, 1200.0), pos2(5e4, -5e4)] {
            assert!(!could_show(screen, at), "{at}");
        }
    }
}
