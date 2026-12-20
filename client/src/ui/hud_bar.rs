//! Shared geometry for the floating Crown HUD and the single Classic bar.
//! Panel input, the camera, tabs and overlays all use the same egui points.

use bevy_egui::egui;
use egui::{pos2, vec2, Color32, Rect, Stroke};

use super::minimap::{map_size, minimap_extent};
use super::theme::palette;
use crate::settings::{HudLayout, Settings};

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
    /// Classic reserves the entire middle section for the map and idle
    /// controls. In Crown, the ground outside the diamond stays playable.
    pub map_slot: Option<Rect>,
    pub tabs: Rect,
}

impl BarLayout {
    /// Above both cards, used by the camera clamp and overlays spanning them.
    pub fn panel_top(&self) -> f32 {
        self.commands.top().min(self.selection.top())
    }

    pub fn left_panel(&self) -> Rect {
        if self.map_slot.is_some() {
            self.commands
        } else {
            self.selection
        }
    }

    /// At the exposed bottom edge the player can pan all the way down.
    /// Over a card, keep the delayed pan strip just above that card.
    pub fn pan_depth(&self, x: f32, bottom: f32) -> f32 {
        if self.map_slot.is_some() {
            return bottom - self.panel_top();
        }
        for panel in [self.selection, self.commands, self.minimap] {
            if panel.x_range().contains(x) {
                return bottom - panel.top();
            }
        }
        0.0
    }
}

pub fn bar_layout(screen: Rect, settings: &Settings) -> BarLayout {
    if settings.hud_layout == HudLayout::Classic {
        return classic_layout(screen, settings);
    }
    let width = screen.width();
    let pad = (width * 0.017).min(18.0);
    let gap = (width * 0.011).min(12.0);
    let floor = screen.bottom() - pad;
    let selection = SELECTION_WIDTH * settings.selection_panel_size;
    let commands = COMMANDS_WIDTH * settings.command_panel_size;

    // Only the terrain scales. Reserve the fixed-width minimap frame first.
    // Shrink the panels together on narrow screens, leaving the centre open
    // on wider ones. A small panel preference mustn't starve its neighbour.
    let trim = minimap_extent(HudLayout::Crown, 0.);
    let terrain = map_size(HudLayout::Crown);
    let room = (width - 2. * (pad + gap) - trim.x).max(0.);
    let fit = (room / (selection + commands + terrain.x * settings.minimap_size)).min(1.);
    let scale = (settings.minimap_size * fit)
        .min((screen.height() * 0.46 - trim.y).max(0.) / terrain.y)
        .min((width * 0.31 - trim.x).max(0.) / terrain.x);
    let map_size = minimap_extent(HudLayout::Crown, scale).min(screen.size());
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
        map_slot: None,
        tabs,
    }
}

/// A low, wide map sits between training on the left and the selected
/// unit's details on the right. Keep the whole strip flush to the window.
fn classic_layout(screen: Rect, settings: &Settings) -> BarLayout {
    let width = screen.width();
    let trim = minimap_extent(HudLayout::Classic, 0.);
    let terrain = map_size(HudLayout::Classic);
    let gutter = (width * 0.007).min(10.);
    let max_height = screen.height() * 0.42;
    let scale = settings
        .minimap_size
        .min((width * 0.34 - 2. * gutter - trim.x).max(0.) / terrain.x)
        .min((max_height - 12. - trim.y).max(0.) / terrain.y);
    let map = minimap_extent(HudLayout::Classic, scale);
    let height = (PANEL_HEIGHT
        * settings
            .selection_panel_size
            .max(settings.command_panel_size))
    .max(130.)
    .max(map.y + 12.)
    .min(max_height);
    let slot = (map.x + 2. * gutter).min(width * 0.4);
    let available = width - slot;
    let min = (available * 0.46).min(238.);
    let wanted = (width * 0.28).clamp(COMMANDS_WIDTH, 580.) * settings.command_panel_size;
    let split = (available * COMMANDS_WIDTH * settings.command_panel_size
        / (COMMANDS_WIDTH * settings.command_panel_size
            + SELECTION_WIDTH * settings.selection_panel_size))
        .min(wanted)
        .clamp(min, available - min);
    let top = screen.bottom() - height;
    let section = |x, w| Rect::from_min_size(pos2(screen.left() + x, top), vec2(w, height));
    let commands = section(0., split);
    let map_slot = section(split, slot);
    let selection = section(split + slot, available - split);
    let minimap = Rect::from_center_size(map_slot.center(), map.min(map_slot.size()));
    let tabs = Rect::from_min_max(
        commands.left_top() + vec2(4., -TAB_HEIGHT),
        commands.right_top() - vec2(4., 0.),
    );
    BarLayout {
        commands,
        selection,
        minimap,
        minimap_scale: scale,
        map_slot: Some(map_slot),
        tabs,
    }
}

/// All three sections share the same ink gradient and a continuous brass rule.
pub(super) fn paint_strip(painter: &egui::Painter, rect: Rect) {
    let mut mesh = egui::Mesh::default();
    let dark = Color32::from_rgb(7, 17, 27);
    mesh.colored_vertex(rect.left_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_top(), BAR_TOP_COLOR);
    mesh.colored_vertex(rect.right_bottom(), dark);
    mesh.colored_vertex(rect.left_bottom(), dark);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    painter.hline(
        rect.x_range(),
        rect.top() + 1.,
        Stroke::new(2., palette::GOLD),
    );
    painter.hline(
        rect.x_range(),
        rect.top() + 5.,
        Stroke::new(1., palette::GOLD_DIM.gamma_multiply(0.7)),
    );
}

/// A bounded child keeps long text or a scroll area from enlarging the
/// panel's input rectangle and intercepting orders on the ground beside it.
pub(super) fn show_panel(
    ctx: &egui::Context,
    id: &str,
    section: Rect,
    mode: HudLayout,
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
            if mode == HudLayout::Classic {
                paint_strip(painter, rect);
            } else {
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
            }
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
                    show_panel(&ctx, id, rect, HudLayout::Crown, |ui, width| {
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
    fn classic_fills_the_bottom_edge_and_keeps_the_map_between_the_panels() {
        for (w, h) in [
            (600., 400.),
            (720., 480.),
            (1024., 700.),
            (1440., 900.),
            (2560., 1440.),
        ] {
            let screen = Rect::from_min_size(pos2(4., 8.), vec2(w, h));
            for (orders, details) in [(0.7, 1.5), (1., 1.), (1.5, 0.7)] {
                for size in [0.7, 1., 1.5] {
                    let hud = bar_layout(
                        screen,
                        &Settings {
                            hud_layout: HudLayout::Classic,
                            selection_panel_size: details,
                            command_panel_size: orders,
                            minimap_size: size,
                            ..Settings::default()
                        },
                    );
                    let slot = hud.map_slot.unwrap();
                    assert_eq!(hud.left_panel(), hud.commands);
                    assert_eq!(hud.commands.left(), screen.left());
                    assert!((hud.commands.right() - slot.left()).abs() < 0.01);
                    assert!((slot.right() - hud.selection.left()).abs() < 0.01);
                    assert!((hud.selection.right() - screen.right()).abs() < 0.01);
                    assert!(slot.contains_rect(hud.minimap));
                    assert!(hud.tabs.right() < hud.minimap.left());
                    assert_eq!(hud.tabs.bottom(), hud.panel_top());
                    for section in [hud.commands, slot, hud.selection] {
                        assert!(section.is_positive());
                        assert_eq!(section.bottom(), screen.bottom());
                        assert_eq!(section.top(), hud.panel_top());
                        assert_eq!(
                            hud.pan_depth(section.center().x, screen.bottom()),
                            section.height()
                        );
                    }
                }
            }
        }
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
