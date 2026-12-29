//! The first clicks, painted on the map. Nothing here sets the selection,
//! moves the pointer or changes where a click will place the building.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Pos2, Stroke};
use shared::{check_site, footprint_tiles, grid_position, BuildingType};

use super::{town, Goal, Tutorial};
use crate::camera::MainCamera;
use crate::fog::{FogOfWar, Knowledge};
use crate::input::{BuildingPlacementState, SelectionState};
use crate::iso::grid_to_screen;
use crate::presentation::{SimVisual, VisualMap};
use crate::render::{occupants, placement_problem};
use crate::session::SimSession;
use crate::settings::Settings;
use crate::ui::idle_buttons::{idle_units, Idle};
use crate::ui::theme::{self, palette};

/// Starting points relative to the capital on the tutorial's fixed map.
/// Approach the grove and peaks from the left to clear the HUD.
fn landmark(kind: BuildingType) -> Option<(f32, f32)> {
    match kind {
        BuildingType::Farm => Some((1., -5.)),
        BuildingType::LumberCamp => Some((-5., -1.)),
        BuildingType::Mine => Some((-0.5, 6.5)),
        _ => None,
    }
}

/// Keep a good spot still while the cursor moves. A new snapshot can add a
/// foundation, move a border, claim a node or spend the price.
#[derive(Default)]
pub(crate) struct Suggestion {
    checked: Option<(BuildingType, u64, bool)>,
    step: Option<IVec2>,
}

impl Suggestion {
    pub(super) fn update(
        &mut self,
        tutorial: &Tutorial,
        session: &SimSession,
        placing: Option<BuildingType>,
        fog: Option<&FogOfWar>,
        clear: impl Fn(f32, f32) -> bool,
    ) -> Option<IVec2> {
        let wanted = placing.filter(|&kind| tutorial.goal() == Some(Goal::Placed(kind)));
        let (Some(kind), Some(fog)) = (wanted, fog) else {
            *self = Self::default();
            return None;
        };
        let tick = session.tick();
        let previous = match self.checked {
            Some((old, then, revealed))
                if old == kind && tick >= then && revealed == fog.revealed() =>
            {
                // Retry a failed search once a second. Check an existing
                // suggestion on every new snapshot.
                if tick == then
                    || (self.step.is_none() && tick - then < u64::from(session.tick_rate))
                {
                    return self.step;
                }
                self.step
            }
            _ => None,
        };
        self.checked = Some((kind, tick, fog.revealed()));
        self.step = suggest(session, fog, kind, previous, clear);
        self.step
    }
}

/// The site must work using only the resources the player knows.
fn suggest(
    session: &SimSession,
    fog: &FogOfWar,
    kind: BuildingType,
    previous: Option<IVec2>,
    clear: impl Fn(f32, f32) -> bool,
) -> Option<IVec2> {
    let info = session.info.as_ref()?;
    let def = info.building_def(kind)?;
    let me = session
        .current
        .as_ref()?
        .players
        .iter()
        .find(|p| p.id == session.player)?;
    if !me.resources.can_afford(&def.cost) {
        return None;
    }
    let mut taken = occupants(session, session.player, Some(fog));
    // An unknown tree or peak still blocks a building and its workers,
    // but can never be the reason we recommend a site.
    if let shared::Placement::NearResource { resource, .. } = def.placement {
        for o in &mut taken {
            if o.kind == shared::OccupantKind::Resource(resource) && !fog.explored_near(o.x, o.z, 0)
            {
                o.claimed = true;
            }
        }
    }
    let legal = |step: &IVec2| {
        let (x, z) = grid_position(step.x, step.y);
        footprint_tiles(def.footprint, x, z).all(|(x, z)| fog.tile(x, z) == Knowledge::InSight)
            && check_site(
                info.map(),
                info.territory(),
                session.player,
                def,
                step.x,
                step.y,
                &taken,
            )
            .is_ok()
    };
    let step = previous.filter(legal).or_else(|| {
        let (x, z) = town::capital(session)?;
        let (dx, dz) = landmark(kind)?;
        let aim = IVec2::new(
            shared::nearest_grid_step(x + dx),
            shared::nearest_grid_step(z + dz),
        );
        // At most four tiles from the landmark, nearest half-tile first.
        let reach = shared::tile_grid_step(4);
        let mut offsets: Vec<_> = (-reach..=reach)
            .flat_map(|i| (-reach..=reach).map(move |j| IVec2::new(i, j)))
            .collect();
        offsets.sort_unstable_by_key(|d| (d.length_squared(), d.x, d.y));
        // Only when choosing a new spot: panning mustn't move the target.
        offsets.into_iter().map(|d| aim + d).find(|step| {
            let (x, z) = grid_position(step.x, step.y);
            clear(x, z) && legal(step)
        })
    })?;
    // The ghost has the last word, including restrictions beyond the site.
    placement_problem(session, session.player, kind, step, Some(fog))
        .is_none()
        .then_some(step)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn ui_guidance(
    mut contexts: EguiContexts,
    tutorial: Res<Tutorial>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    placement: Res<BuildingPlacementState>,
    fog: Option<Res<FogOfWar>>,
    settings: Res<Settings>,
    camera: Query<(&Camera, &GlobalTransform), With<MainCamera>>,
    visuals: Res<VisualMap>,
    sprites: Query<(&SimVisual, &Transform)>,
    mut suggestion: Local<Suggestion>,
) {
    let guiding = match tutorial.goal() {
        Some(Goal::SelectCitizens) => true,
        Some(Goal::Placed(kind)) => landmark(kind).is_some(),
        _ => false,
    };
    if !guiding || selection.active_player != session.player || !session.started {
        *suggestion = Suggestion::default();
        return;
    }
    let (Ok(ctx), Ok((camera, transform))) = (contexts.ctx_mut(), camera.single()) else {
        return;
    };
    let project = |world: Vec2| {
        let point = camera.world_to_viewport(transform, world.extend(0.)).ok()?
            / settings.ui_scale.max(0.1);
        Some(pos2(point.x, point.y))
    };
    let painter = ctx.layer_painter(egui::LayerId::background());
    // Hovering a legal site adds two forecast lines to the placement
    // plaque. Leave room for them before the pointer gets there.
    let plaque = ctx
        .memory(|m| m.area_rect(egui::Id::new("placement_indicator")))
        .map(|r| r.expand2(vec2(14., 56.)));
    let visible = |at: Pos2| {
        ctx.viewport_rect().shrink(12.).contains(at)
            && plaque.is_none_or(|r| !r.contains(at))
            && [
                egui::Vec2::ZERO,
                vec2(0., -14.),
                vec2(0., 14.),
                vec2(-14., 0.),
                vec2(14., 0.),
            ]
            .into_iter()
            .all(|offset| !crate::ui::takes_clicks(ctx, at + offset))
    };
    let clear = |x, z| project(grid_to_screen(x, z)).is_some_and(visible);
    let step = suggestion.update(
        &tutorial,
        &session,
        placement.placing,
        fog.as_deref(),
        clear,
    );
    // Placing a building can leave its foundation selected. Point to
    // an idle citizen so the previous crew can finish their work.
    let has_citizen = || {
        selection.selected.iter().any(|&id| {
            visuals
                .root(id)
                .and_then(|root| sprites.get(root).ok())
                .is_some_and(|(v, _)| v.kind == shared::EntityType::Unit(shared::UnitType::Citizen))
        })
    };
    if placement.placing.is_none() && !has_citizen() {
        for (id, _) in idle_units(&session, Idle::Citizens, session.player) {
            let Some((visual, at)) = visuals.root(id).and_then(|root| sprites.get(root).ok())
            else {
                continue;
            };
            let Some(head) = project(
                at.translation.truncate() + Vec2::new(visual.pick.center().x, visual.pick.max.y),
            ) else {
                continue;
            };
            if visual.revealed && ctx.viewport_rect().contains(head) {
                arrow(&painter, head);
                break;
            }
        }
    }
    if let (Some(step), Some(kind)) = (step, placement.placing) {
        let Some(def) = session
            .info
            .as_ref()
            .and_then(|info| info.building_def(kind))
        else {
            return;
        };
        let (x, z) = grid_position(step.x, step.y);
        let h = def.footprint as f32 * 0.5;
        let Some(center) = project(grid_to_screen(x, z)) else {
            return;
        };
        if !ctx.viewport_rect().contains(center) {
            return;
        }
        let Some(right) = project(grid_to_screen(x + h, z - h)) else {
            return;
        };
        let Some(top) = project(grid_to_screen(x + h, z + h)) else {
            return;
        };
        footprint(&painter, center, right - center, top - center, visible);
    }
}

fn arrow(p: &egui::Painter, at: Pos2) {
    let tip = at - vec2(0., 4.);
    for (width, ink) in [(7., palette::INK_DEEP), (4., palette::GOLD_BRIGHT)] {
        let stroke = Stroke::new(width, ink);
        p.line_segment([tip - vec2(0., 24.), tip], stroke);
        p.add(egui::Shape::line(
            vec![tip - vec2(10., 10.), tip, tip + vec2(10., -10.)],
            stroke,
        ));
    }
}

/// Four open corners leave the ghost, roads and node colours readable.
fn footprint(
    p: &egui::Painter,
    at: Pos2,
    right: egui::Vec2,
    top: egui::Vec2,
    visible: impl Fn(Pos2) -> bool,
) {
    // Keep the same productive site when a panel would clip the outline.
    // The gold diamond alone still marks the exact click.
    theme::paint_diamond(p, at, 12., palette::INK_DEEP);
    theme::paint_diamond(p, at, 9., palette::GOLD_BRIGHT);
    theme::paint_diamond(p, at, 4., palette::INK_DEEP);
    let points = [at + right, at + top, at - right, at - top];
    if !points.into_iter().all(visible) {
        return;
    }
    for (width, ink) in [(5., palette::INK_DEEP), (2.5, palette::GOLD_BRIGHT)] {
        for (i, &corner) in points.iter().enumerate() {
            let from = corner.lerp(points[(i + 3) % 4], 0.32);
            let to = corner.lerp(points[(i + 1) % 4], 0.32);
            p.add(egui::Shape::line(
                vec![from, corner, to],
                Stroke::new(width, ink),
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_over_one_corner_leaves_just_the_center_diamond() {
        let at = pos2(352., 364.);
        let bounds = |menu_top: f32| {
            let ctx = egui::Context::default();
            ctx.begin_pass(egui::RawInput::default());
            let painter = ctx.layer_painter(egui::LayerId::background());
            footprint(&painter, at, vec2(64., 0.), vec2(0., -32.), |p| {
                p.y < menu_top
            });
            let output = ctx.end_pass();
            let rect = output
                .shapes
                .iter()
                .fold(egui::Rect::NOTHING, |rect, shape| {
                    rect.union(shape.shape.visual_bounding_rect())
                });
            output.drop_without_applying_deltas();
            rect
        };
        let compact = bounds(380.);
        assert!(compact.contains(at) && compact.bottom() < 380.);
        assert!(bounds(450.).contains(at + vec2(0., 32.)));
    }
}
