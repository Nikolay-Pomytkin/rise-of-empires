//! Match HUD geometry in egui points. The selection and orders float together
//! on the left. The diamond map sits independently on the right. Only the
//! individual panels take clicks, including when the map shows through a gap.

use bevy_egui::egui;
use egui::{pos2, vec2, Color32, Rect, Stroke};

use super::minimap::{minimap_extent, minimap_width};
use super::theme::palette;
use crate::settings::Settings;

const SELECTION_WIDTH: f32 = 445.0;
const COMMANDS_WIDTH: f32 = 388.0;
const PANEL_HEIGHT: f32 = 150.0;
const TAB_HEIGHT: f32 = 24.0;
pub(super) const WELL_MARGIN: egui::Vec2 = vec2(12.0, 10.0);
pub(super) const BAR_TOP_COLOR: Color32 = Color32::from_rgb(22, 36, 50);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BarLayout {
    pub selection: Rect,
    pub commands: Rect,
    /// Outer bounds of the diamond, including its frame.
    pub minimap: Rect,
    pub minimap_scale: f32,
    pub tabs: Rect,
}

impl BarLayout {
    /// Above both cards, used by the camera clamp and overlays spanning them.
    pub fn panel_top(&self) -> f32 {
        self.commands.top().min(self.selection.top())
    }

    /// At the exposed bottom edge the player can pan all the way down.
    /// Over a card, keep the delayed pan strip just above that card.
    pub fn pan_depth(&self, x: f32, bottom: f32) -> f32 {
        for panel in [self.selection, self.commands, self.minimap] {
            if panel.x_range().contains(x) {
                return bottom - panel.top();
            }
        }
        0.0
    }
}

pub fn bar_layout(screen: Rect, settings: &Settings) -> BarLayout {
    let width = screen.width();
    let pad = (width * 0.017).min(18.0);
    let gap = (width * 0.011).min(12.0);
    let floor = screen.bottom() - pad;
    let selection = SELECTION_WIDTH * settings.selection_panel_size;
    let commands = COMMANDS_WIDTH * settings.command_panel_size;

    // Only the terrain scales. Reserve the fixed-width minimap frame first.
    // Shrink the panels together on narrow screens, leaving the centre open
    // on wider ones. A small panel preference mustn't starve its neighbour.
    let trim = minimap_extent(0.0).x;
    let room = (width - 2.0 * (pad + gap) - trim).max(0.0);
    let fit = (room / (selection + commands + minimap_width(settings.minimap_size))).min(1.0);
    let scale = (settings.minimap_size * fit)
        .min((screen.height() * 0.46 - trim).max(0.0) / minimap_width(1.0));
    let map_size = minimap_extent(scale).min(screen.size());
    let minimap = Rect::from_min_size(
        pos2(screen.right() - pad - map_size.x, floor - map_size.y),
        map_size,
    );
    let available = (minimap.left() - screen.left() - pad - gap * 2.0).max(0.0);
    let used = available.min(selection + commands);
    // Protect a usable command grid and selection readout even when one
    // setting is at its minimum and the other at its maximum.
    let minimum = (used * 0.46).min(238.0);
    let command_width = (used * commands / (commands + selection)).clamp(minimum, used - minimum);
    let panel = |x, w, size: f32| {
        let h = (PANEL_HEIGHT * size).max(130.0).min(screen.height() * 0.42);
        Rect::from_min_size(pos2(x, floor - h), vec2(w, h))
    };
    let selection = panel(
        screen.left() + pad,
        used - command_width,
        settings.selection_panel_size,
    );
    let commands = panel(
        selection.right() + gap,
        command_width,
        settings.command_panel_size,
    );
    let tabs = Rect::from_min_max(
        pos2(
            selection.left() + 6.0,
            selection.top().min(commands.top()) - TAB_HEIGHT,
        ),
        pos2(commands.right() - 6.0, selection.top().min(commands.top())),
    );
    BarLayout {
        selection,
        commands,
        minimap,
        minimap_scale: scale,
        tabs,
    }
}

/// A bounded child keeps long text or a scroll area from enlarging the
/// panel's input rectangle and intercepting orders on the ground beside it.
pub(super) fn show_panel(
    ctx: &egui::Context,
    id: &str,
    section: Rect,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) {
    if section.width() < 40.0 || section.height() < 30.0 {
        return;
    }
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(section.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(section.size(), egui::Sense::click());
            let painter = ui.painter();
            painter.add(ui.visuals().window_shadow.as_shape(rect, 11));
            painter.rect(
                rect,
                11.0,
                Color32::from_rgba_unmultiplied(10, 26, 40, 241),
                Stroke::new(1.25, palette::GOLD),
                egui::StrokeKind::Inside,
            );
            painter.rect_stroke(
                rect.shrink(4.0),
                7.0,
                Stroke::new(1.0, palette::GOLD_DIM.gamma_multiply(0.55)),
                egui::StrokeKind::Inside,
            );
            let inner = rect.shrink2(WELL_MARGIN);
            let mut content = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            content.set_clip_rect(rect.shrink(4.0));
            content.set_width(inner.width());
            add_contents(&mut content, inner.width());
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cards_take_the_pointer() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(pos2(0., 0.), vec2(1600., 900.));
        let hud = bar_layout(screen, &Settings::default());
        let y = hud.selection.center().y;
        for (pointer, blocked) in [
            (hud.selection.center(), true),
            (hud.commands.center(), true),
            (hud.commands.min + vec2(3., 3.), true),
            (pos2(hud.selection.right() + 6., y), false),
            (pos2(hud.commands.right() + 24., y), false),
            (pos2(hud.commands.center().x, screen.bottom() - 3.), false),
        ] {
            for _ in 0..2 {
                ctx.begin_pass(egui::RawInput {
                    screen_rect: Some(screen),
                    events: vec![egui::Event::PointerMoved(pointer)],
                    ..Default::default()
                });
                for (id, rect) in [("selection", hud.selection), ("commands", hud.commands)] {
                    show_panel(&ctx, id, rect, |ui, width| {
                        ui.allocate_exact_size(vec2(width + 60., 20.), egui::Sense::hover());
                    });
                }
                ctx.end_pass().drop_without_applying_deltas();
            }
            assert_eq!(crate::ui::pointer_over_ui(&ctx), blocked, "{pointer:?}");
        }
    }

    #[test]
    fn the_minimap_stays_on_the_right_and_the_gap_grows_with_the_window() {
        let screen = Rect::from_min_size(pos2(0., 0.), vec2(1600., 900.));
        let hud = bar_layout(screen, &Settings::default());
        assert_eq!(hud.minimap_scale, 1.);
        assert!(hud.commands.right() + 400. < hud.minimap.left());
        assert_eq!(hud.pan_depth(1100., 900.), 0.);
        assert_eq!(
            hud.pan_depth(hud.commands.center().x, 900.),
            900. - hud.commands.top()
        );
        assert_eq!(hud.minimap.right(), 1582.);
    }

    #[test]
    fn all_panel_preferences_fit_on_compact_and_wide_views() {
        for (w, h) in [
            (120., 400.),
            (400., 350.),
            (600., 400.),
            (720., 480.),
            (900., 600.),
            (1440., 900.),
            (2560., 1440.),
        ] {
            let screen = Rect::from_min_size(pos2(4., 8.), vec2(w, h));
            for a in [0.7, 1., 1.5] {
                for b in [0.7, 1., 1.5] {
                    for c in [0.7, 1., 1.5] {
                        let settings = Settings {
                            selection_panel_size: a,
                            command_panel_size: b,
                            minimap_size: c,
                            ..Settings::default()
                        };
                        let hud = bar_layout(screen, &settings);
                        for rect in [hud.selection, hud.commands, hud.minimap, hud.tabs] {
                            assert!(screen.contains_rect(rect) && rect.is_positive(), "{hud:?}");
                        }
                        assert!(hud.selection.right() < hud.commands.left());
                        assert!(hud.commands.right() < hud.minimap.left());
                        assert_eq!(hud.tabs.bottom(), hud.panel_top());
                        assert!(hud.minimap_scale <= c);
                        if w >= 600. {
                            assert!(
                                hud.commands.width() > 172. && hud.selection.width() > 172.,
                                "{hud:?}"
                            );
                        }
                    }
                }
            }
        }
    }
}
