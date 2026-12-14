//! A tab on the bar's top edge for each control group with anyone in it,
//! beside the clock's: the group's number and how many it holds. A click
//! calls the group up, as its number key does, and a second click soon
//! after brings the camera to it (`control_groups::call_up`). The tab of
//! the group that is selected is lit. Tabs that don't fit before the
//! minimap's housing are left off; their keys still work.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, FontId, Rect, Shape, Stroke};

use super::hud_bar::{bar_layout, BarLayout, BAR_TOP_COLOR};
use super::theme::palette;
use crate::camera::MainCamera;
use crate::control_groups::{call_up, ControlGroups, KEY_ORDER};
use crate::game_state::GameState;
use crate::input::SelectionState;
use crate::session::SimSession;
use crate::settings::Settings;

/// The widest a tab is, and the narrowest it gets to fit more.
const WIDEST: f32 = 46.0;
const NARROWEST: f32 = 30.0;
/// Space between the tabs, and before the clock's and the housing.
const GAP: f32 = 3.0;
/// How far in each side slants, as on the clock's tab.
const SLANT: f32 = 6.0;

/// How far right the tabs may reach at height `y` before the minimap's
/// housing, whose upper left side slopes in from its left corner.
fn room_before_housing(layout: &BarLayout, y: f32) -> f32 {
    let [top, _, _, left] = super::minimap::housing_corners(layout);
    if y >= left.y || left.y <= top.y {
        return left.x;
    }
    if y <= top.y {
        return top.x;
    }
    left.x + (top.x - left.x) * (left.y - y) / (left.y - top.y)
}

/// How wide each of `count` tabs is in `room`, and how many fit.
fn fit(count: usize, room: f32) -> (f32, usize) {
    if count == 0 || room <= 0.0 {
        return (WIDEST, 0);
    }
    let width = (room / count as f32 - GAP).clamp(NARROWEST, WIDEST);
    let fits = ((room + GAP) / (width + GAP)).floor() as usize;
    (width, fits.min(count))
}

#[allow(clippy::too_many_arguments)]
pub fn ui_group_tabs(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    time: Res<Time>,
    mut groups: ResMut<ControlGroups>,
    mut selection: ResMut<SelectionState>,
    mut camera: Query<&mut Transform, With<MainCamera>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let Some(snapshot) = session.current.as_ref() else {
        return;
    };
    let player = selection.active_player;
    let shown: Vec<(usize, Vec<shared::EntityId>)> = KEY_ORDER
        .iter()
        .map(|&slot| (slot, groups.members(slot, snapshot, player)))
        .filter(|(_, members)| !members.is_empty())
        .collect();
    if shown.is_empty() {
        return;
    }
    let layout = bar_layout(ctx.viewport_rect(), &settings);
    let height = layout.tab.height();
    let left = layout.tab.right() + GAP;
    // The housing slopes away going up, so the tabs' bottom edge is the
    // tightest.
    let right = room_before_housing(&layout, layout.tab.bottom()) - GAP;
    let (width, fits) = fit(shown.len(), right - left);
    if fits == 0 {
        return;
    }
    // Paused, the tabs are drawn but take no clicks.
    let interactive = *state.get() == GameState::InGame;
    let mut sorted_selection = selection.selected.clone();
    sorted_selection.sort();
    let mut called: Option<usize> = None;
    egui::Area::new(egui::Id::new("group_tabs"))
        .fixed_pos(pos2(left, layout.tab.top()))
        .constrain(false)
        .show(ctx, |ui| {
            let strip = vec2(fits as f32 * (width + GAP) - GAP, height);
            let (area, _) = ui.allocate_exact_size(strip, egui::Sense::hover());
            for (i, (slot, members)) in shown.iter().take(fits).enumerate() {
                let rect = Rect::from_min_size(
                    pos2(area.left() + i as f32 * (width + GAP), area.top()),
                    vec2(width, height),
                );
                let mut sorted = members.clone();
                sorted.sort();
                let selected = sorted == sorted_selection;
                let hovered = if interactive {
                    let response = ui
                        .interact(rect, ui.id().with(("group", *slot)), egui::Sense::click())
                        .on_hover_text(format!(
                            "Group {slot}: {}\nClick or press {slot} to select it, twice to go \
                             there\nCtrl+{slot} makes the selection this group, Shift+{slot} \
                             adds it to the selection",
                            members.len()
                        ));
                    if response.clicked() {
                        called = Some(*slot);
                    }
                    response.hovered()
                } else {
                    false
                };
                paint_tab(ui.painter(), rect, *slot, members.len(), selected, hovered);
            }
        });
    if let Some(slot) = called {
        let mut camera = camera.single_mut().ok();
        call_up(
            &mut groups,
            slot,
            false,
            time.elapsed_secs_f64(),
            snapshot,
            &mut selection,
            camera.as_deref_mut(),
        );
    }
}

/// A tab with slanted sides standing on the bar's rule, like the clock's:
/// the group's number in gold and how many it holds beside it. Lit while
/// the group is what is selected.
fn paint_tab(
    painter: &egui::Painter,
    rect: Rect,
    slot: usize,
    count: usize,
    selected: bool,
    hovered: bool,
) {
    let outline = vec![
        rect.left_bottom(),
        rect.left_top() + vec2(SLANT, 0.0),
        rect.right_top() - vec2(SLANT, 0.0),
        rect.right_bottom(),
    ];
    let fill = if selected || hovered {
        palette::BUTTON_HOVER
    } else {
        BAR_TOP_COLOR
    };
    let (edge, number) = if selected {
        (palette::GOLD_BRIGHT, palette::GOLD_BRIGHT)
    } else if hovered {
        (palette::GOLD, palette::GOLD_BRIGHT)
    } else {
        (palette::GOLD_DIM, palette::GOLD)
    };
    painter.add(Shape::convex_polygon(outline.clone(), fill, Stroke::NONE));
    painter.add(Shape::line(outline, Stroke::new(1.5_f32, edge)));
    let y = rect.center().y + 1.0;
    painter.text(
        pos2(rect.left() + SLANT + 3.0, y),
        Align2::LEFT_CENTER,
        slot.to_string(),
        FontId::proportional(14.0),
        number,
    );
    painter.text(
        pos2(rect.right() - SLANT - 2.0, y + 1.0),
        Align2::RIGHT_CENTER,
        count.to_string(),
        FontId::proportional(11.0),
        palette::PARCHMENT_DIM,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_narrow_to_fit_and_the_rest_are_left_off() {
        // Room for every tab at full width.
        assert_eq!(fit(3, 300.0), (WIDEST, 3));
        // Narrower, to fit ten.
        let (width, fits) = fit(10, 340.0);
        assert!(width < WIDEST && width >= NARROWEST);
        assert_eq!(fits, 10);
        // At the narrowest, those that still don't fit are left off.
        let (width, fits) = fit(10, 200.0);
        assert_eq!(width, NARROWEST);
        assert_eq!(fits, 6);
        assert!(fits as f32 * (width + GAP) - GAP <= 200.0);
        assert_eq!(fit(4, 0.0).1, 0);
    }

    #[test]
    fn the_tabs_stop_before_the_minimap() {
        let settings = Settings::default();
        for size in [vec2(1440.0, 900.0), vec2(1024.0, 700.0)] {
            let layout = bar_layout(Rect::from_min_size(pos2(0.0, 0.0), size), &settings);
            let [top, _, _, left] = super::super::minimap::housing_corners(&layout);
            let reach = room_before_housing(&layout, layout.tab.bottom());
            // Right of the clock's tab, inside the housing's corners.
            assert!(reach > layout.tab.right(), "{size:?}: {reach}");
            assert!(reach >= left.x && reach <= top.x, "{size:?}: {reach}");
        }
    }
}
