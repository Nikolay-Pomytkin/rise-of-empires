//! The bar along the bottom of the screen, docked edge to edge: the commands
//! at the left, the minimap beside them in its housing, and the selection
//! filling the rest. A tab on the bar's top edge holds the pause button and
//! the match clock.
//!
//! This module lays the bar out ([`bar_layout`]), paints its sections
//! ([`paint_section`]), shows the two side sections ([`show_panel`]) and draws
//! the tab ([`ui_bar_tab`]). The sections draw their own contents
//! (`command_card`, `selection`); the minimap draws its own section and
//! housing. Each section's size is a setting ([`Settings`]).

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Color32, FontId, Mesh, Painter, Rect, Shape, Stroke};

use super::minimap::minimap_extent;
use super::theme::{self, palette};
use crate::game_state::GameState;
use crate::session::SimSession;
use crate::settings::Settings;

/// Height of the bar at its normal size, in logical pixels.
const BAR_HEIGHT: f32 = 184.0;
/// Width of the command section at its normal size.
const COMMANDS_WIDTH: f32 = 420.0;
/// The narrowest the selection section gets; the command section gives way
/// first on a small window.
const SELECTION_MIN: f32 = 300.0;
/// Room either side of the minimap's housing.
const MINIMAP_SIDE: f32 = 10.0;
/// The tab on the bar's top edge.
const TAB: egui::Vec2 = vec2(136.0, 24.0);
/// Space between a section's edge and its contents.
pub(super) const WELL_MARGIN: egui::Vec2 = vec2(14.0, 12.0);

pub(super) const BAR_TOP_COLOR: Color32 = Color32::from_rgb(22, 36, 50);
const BAR_BOTTOM_COLOR: Color32 = Color32::from_rgb(8, 14, 21);
/// The sunken well each side section's contents sit in.
const WELL_COLOR: Color32 = Color32::from_rgba_premultiplied(4, 8, 12, 110);

/// Where everything on the bar goes, for a screen and the panel sizes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLayout {
    /// The whole bar, along the bottom of the screen.
    pub bar: Rect,
    /// The command section, at the left.
    pub commands: Rect,
    /// The minimap's section, beside the commands. Its housing rises a
    /// little above the bar.
    pub minimap: Rect,
    /// The selection section: the rest of the bar.
    pub selection: Rect,
    /// The tab on the bar's top edge, above the commands.
    pub tab: Rect,
}

/// The bar's height: the taller of the command and selection sections.
pub fn bar_height(settings: &Settings) -> f32 {
    BAR_HEIGHT
        * settings
            .command_panel_size
            .max(settings.selection_panel_size)
}

/// How much of the bottom of the screen the bar covers, in logical pixels
/// (the camera lets the map's edge scroll clear of it).
pub fn hud_height(settings: &Settings) -> f32 {
    bar_height(settings)
}

/// Lay the bar out along the bottom of `screen`.
pub fn bar_layout(screen: Rect, settings: &Settings) -> BarLayout {
    let bar = Rect::from_min_max(
        pos2(screen.left(), screen.bottom() - bar_height(settings)),
        screen.right_bottom(),
    );
    let minimap_width = minimap_extent(settings.minimap_size).x + 2.0 * MINIMAP_SIDE;
    let commands_width = (COMMANDS_WIDTH * settings.command_panel_size)
        .min(bar.width() - minimap_width - SELECTION_MIN)
        .max(0.0);
    let split = |left: f32, width: f32| {
        Rect::from_min_max(pos2(left, bar.top()), pos2(left + width, bar.bottom()))
    };
    let commands = split(bar.left(), commands_width);
    let minimap = split(commands.right(), minimap_width);
    let selection = Rect::from_min_max(pos2(minimap.right(), bar.top()), bar.right_bottom());
    let tab = Rect::from_min_size(pos2(bar.left() + 16.0, bar.top() - TAB.y), TAB);
    BarLayout {
        bar,
        commands,
        minimap,
        selection,
        tab,
    }
}

/// Paint one section of the bar: a wash from lighter ink at the top to deep
/// ink at the bottom, under a gilded rule along the bar's top edge. The
/// sections meet seamlessly.
pub(super) fn paint_section(painter: &Painter, rect: Rect) {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_bottom(), BAR_BOTTOM_COLOR);
    mesh.colored_vertex(rect.left_bottom(), BAR_BOTTOM_COLOR);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(mesh));
    // A soft highlight under the rule, then the rule itself.
    painter.line_segment(
        [
            pos2(rect.left(), rect.top() + 3.0),
            pos2(rect.right(), rect.top() + 3.0),
        ],
        Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.45)),
    );
    painter.line_segment(
        [
            pos2(rect.left(), rect.top() + 0.75),
            pos2(rect.right(), rect.top() + 0.75),
        ],
        Stroke::new(1.5, palette::GOLD),
    );
}

/// A gilded upright between two sections, at `x`, with a small diamond
/// where it meets the top rule.
pub(super) fn paint_divider(painter: &Painter, x: f32, bar: Rect) {
    painter.line_segment(
        [pos2(x, bar.top() + 8.0), pos2(x, bar.bottom() - 8.0)],
        Stroke::new(1.0, palette::GOLD_DIM),
    );
    theme::paint_diamond(painter, pos2(x, bar.top() + 1.0), 3.5, palette::GOLD);
}

/// Show a side section of the bar at `section`, with `add_contents` laid out
/// in a sunken well inside it. The section is one area covering all of it,
/// so all of it is UI to egui: clicks on its empty parts never reach the
/// map, and the camera's edge pan treats it as UI. (Painted on the
/// background layer it would not be: egui counts that layer as the map's.)
pub(super) fn show_panel(
    ctx: &egui::Context,
    id: &str,
    section: Rect,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(section.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(section.size(), egui::Sense::click());
            paint_section(ui.painter(), rect);
            if rect.width() < 40.0 {
                return;
            }
            let well = Rect::from_min_max(rect.min + vec2(8.0, 8.0), rect.max - vec2(8.0, 6.0));
            ui.painter().rect(
                well,
                4.0,
                WELL_COLOR,
                Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.35)),
                egui::StrokeKind::Inside,
            );
            let inner = Rect::from_min_max(rect.min + WELL_MARGIN, rect.max - WELL_MARGIN);
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.set_clip_rect(well.shrink(1.0));
                ui.set_width(inner.width());
                add_contents(ui, inner.width());
            });
        });
}

/// "08:05", or "1:02:09" past the hour.
pub(super) fn clock_label(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// The tab on the bar's top edge: a pause button and the match clock.
pub fn ui_bar_tab(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    settings: Res<Settings>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let tab = bar_layout(ctx.screen_rect(), &settings).tab;
    let seconds = session.tick() / u64::from(session.tick_rate.max(1));
    let paused = *state.get() == GameState::Paused;
    egui::Area::new(egui::Id::new("bar_tab"))
        .fixed_pos(tab.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(tab.size(), egui::Sense::hover());
            let painter = ui.painter();
            // A tab with slanted sides, open at the bottom where it meets
            // the bar.
            let slant = 10.0;
            let outline = vec![
                rect.left_bottom() + vec2(0.0, 1.0),
                rect.left_top() + vec2(slant, 0.0),
                rect.right_top() - vec2(slant, 0.0),
                rect.right_bottom() + vec2(0.0, 1.0),
            ];
            painter.add(Shape::convex_polygon(
                outline.clone(),
                BAR_TOP_COLOR,
                Stroke::NONE,
            ));
            painter.add(Shape::line(outline, Stroke::new(1.5, palette::GOLD)));

            // Pause.
            let button = Rect::from_center_size(
                pos2(rect.left() + slant + 14.0, rect.center().y + 1.0),
                vec2(22.0, 18.0),
            );
            let response = ui
                .interact(button, ui.id().with("pause"), egui::Sense::click())
                .on_hover_text(if paused { "Paused" } else { "Pause (Esc)" });
            let color = if response.hovered() && !paused {
                palette::GOLD_BRIGHT
            } else {
                palette::GOLD
            };
            for dx in [-3.5, 3.5] {
                let bar = Rect::from_center_size(button.center() + vec2(dx, 0.0), vec2(3.5, 11.0));
                painter.rect_filled(bar, 1.0, color);
            }
            if response.clicked() && !paused {
                next_state.set(GameState::Paused);
            }

            // The clock.
            painter.text(
                pos2(button.right() + 10.0, rect.center().y + 1.0),
                Align2::LEFT_CENTER,
                clock_label(seconds),
                FontId::monospace(13.0),
                palette::PARCHMENT,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ctx: &egui::Context, pointer: egui::Pos2, section: Rect) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0))),
            events: vec![egui::Event::PointerMoved(pointer)],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            show_panel(ctx, "panel", section, |ui, width| {
                ui.allocate_exact_size(vec2(width, 20.0), egui::Sense::click());
            });
        });
    }

    #[test]
    fn the_whole_panel_is_ui() {
        let ctx = egui::Context::default();
        let section = Rect::from_min_size(pos2(0.0, 716.0), vec2(520.0, 184.0));
        for pointer in [pos2(420.0, 885.0), pos2(3.0, 720.0), pos2(200.0, 730.0)] {
            frame(&ctx, pointer, section);
            frame(&ctx, pointer, section);
            assert!(ctx.is_pointer_over_area(), "{pointer:?}");
        }
        frame(&ctx, pos2(700.0, 400.0), section);
        assert!(!ctx.is_pointer_over_area());
    }

    #[test]
    fn the_bar_spans_the_screen_in_three_sections() {
        let settings = Settings::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1440.0, 900.0));
        let layout = bar_layout(screen, &settings);
        assert_eq!(layout.bar.bottom(), 900.0);
        assert_eq!(layout.bar.width(), 1440.0);
        // Left to right, edge to edge: commands, minimap, selection.
        assert_eq!(layout.commands.left(), 0.0);
        assert_eq!(layout.commands.right(), layout.minimap.left());
        assert_eq!(layout.minimap.right(), layout.selection.left());
        assert_eq!(layout.selection.right(), 1440.0);
        for section in [layout.commands, layout.minimap, layout.selection] {
            assert_eq!((section.top(), section.bottom()), (layout.bar.top(), 900.0));
        }
        // The tab sits on the bar's top edge.
        assert_eq!(layout.tab.bottom(), layout.bar.top());
        assert_eq!(hud_height(&settings), layout.bar.height());
    }

    #[test]
    fn on_a_small_window_the_commands_give_way() {
        let settings = Settings::default();
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1024.0, 700.0));
        let layout = bar_layout(screen, &settings);
        assert!(layout.selection.width() >= SELECTION_MIN - 0.01);
        assert!(layout.commands.width() < COMMANDS_WIDTH);
        assert_eq!(layout.selection.right(), 1024.0);
    }

    #[test]
    fn larger_panels_make_a_taller_bar() {
        let normal = Settings::default();
        let large = Settings {
            selection_panel_size: 1.2,
            ..Settings::default()
        };
        assert!(bar_height(&large) > bar_height(&normal));
    }

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock_label(0), "00:00");
        assert_eq!(clock_label(485), "08:05");
        assert_eq!(clock_label(3729), "1:02:09");
    }
}
