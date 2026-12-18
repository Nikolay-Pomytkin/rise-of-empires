//! Settings screen, opened from the main menu or the pause menu.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Color32};

use super::theme::{self, palette};
use crate::save_load::AUTOSAVE_MINUTES;
use crate::settings::{
    FogStyle, FrameLimit, HealthBars, MarkerStyle, RenderScale, Settings, SettingsMenu,
};

const WIDTH: f32 = 460.0;
const LABEL_WIDTH: f32 = 170.0;
const ROW_HEIGHT: f32 = 27.0;
const CHOICE: egui::Vec2 = egui::vec2(92.0, 26.0);
/// A tile of a row of four, which take the room of three.
const NARROW_CHOICE: egui::Vec2 = egui::vec2(67.5, 26.0);
const BUTTON_SIZE: egui::Vec2 = egui::vec2(180.0, 40.0);
/// The least height the rows are given, however short the window.
const MIN_ROWS_HEIGHT: f32 = 120.0;

pub fn ui_settings_menu(
    mut contexts: EguiContexts,
    mut menu: ResMut<SettingsMenu>,
    mut settings: ResMut<Settings>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    if !menu.open {
        return;
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        menu.open = false;
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_modal_scrim(ctx);

    // Edit a copy so the resource only reports a change (and saves) when a
    // value really changes.
    let mut edited = settings.clone();
    // The rows scroll when the window is too short for them all, between a
    // heading and buttons that stay put. How tall those are is measured as
    // they are laid out, a frame behind.
    let around_id = egui::Id::new("settings_menu_around_rows");
    let around: f32 = ctx.data(|data| data.get_temp(around_id)).unwrap_or(240.0);
    let room = (ctx.viewport_rect().height() - around).max(MIN_ROWS_HEIGHT);
    egui::Area::new(egui::Id::new("settings_menu"))
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let plaque = theme::plaque_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                style_controls(ui);
                ui.vertical_centered(|ui| theme::paint_heading(ui, "Settings", ""));
                ui.add_space(6.0);

                let rows = egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        ui.set_width(WIDTH);
                        section(ui, "Camera");
                        row(ui, "Edge scrolling", |ui| on_off(ui, &mut edited.edge_pan));
                        row(ui, "Scroll speed", |ui| {
                            slider(ui, &mut edited.pan_speed, Settings::PAN_SPEED_RANGE)
                        });

                        section(ui, "Audio");
                        row(ui, "Mute all", |ui| on_off(ui, &mut edited.muted));
                        note(
                            ui,
                            "Silence everything. The levels below stay as you set them.",
                        );
                        row(ui, "Master", |ui| {
                            volume_slider(ui, &mut edited.master_volume)
                        });
                        note(ui, "How loud music, effects and ambience are together.");
                        row(ui, "Music", |ui| {
                            volume_slider(ui, &mut edited.music_volume)
                        });
                        note(ui, "The menu and the match.");
                        row(ui, "Effects", |ui| {
                            volume_slider(ui, &mut edited.effects_volume)
                        });
                        note(ui, "Units, combat, the interface and alerts.");
                        row(ui, "Ambience", |ui| {
                            volume_slider(ui, &mut edited.ambience_volume)
                        });
                        note(ui, "Markets, harbors, construction and workshops.");

                        section(ui, "Interface");
                        row(ui, "Health bars", |ui| {
                            for mode in HealthBars::ALL {
                                if choice(ui, mode.label(), edited.health_bars == mode) {
                                    edited.health_bars = mode;
                                }
                            }
                        });
                        // Tiles rather than a slider: the menu resizes as the value
                        // changes, which would pull a slider out from under the cursor.
                        row(ui, "Interface size", |ui| {
                            for (label, scale) in [("Small", 0.9), ("Normal", 1.0), ("Large", 1.2)]
                            {
                                if choice(ui, label, (edited.ui_scale - scale).abs() < 0.01) {
                                    edited.ui_scale = scale;
                                }
                            }
                        });
                        for (label, size) in [
                            ("Command panel", &mut edited.command_panel_size),
                            ("Minimap", &mut edited.minimap_size),
                            ("Selection panel", &mut edited.selection_panel_size),
                        ] {
                            row(ui, label, |ui| {
                                for (name, value) in crate::settings::Settings::PANEL_SIZES {
                                    if choice(ui, name, (*size - value).abs() < 0.01) {
                                        *size = value;
                                    }
                                }
                            });
                        }
                        // Auto finds what the machine draws in time. The others
                        // are the same on an ordinary display; on a denser one,
                        // fewer pixels for the map and a faster frame. Four to
                        // the row, in the room three take elsewhere.
                        row(ui, "Map resolution", |ui| {
                            for scale in RenderScale::ALL {
                                let chosen = edited.render_scale == scale;
                                if choice_sized(ui, scale.label(), chosen, NARROW_CHOICE) {
                                    edited.render_scale = scale;
                                }
                            }
                        });
                        // In a match; a menu draws only as it needs to.
                        row(ui, "Frame rate", |ui| {
                            for limit in FrameLimit::ALL {
                                if choice(ui, limit.label(), edited.frame_limit == limit) {
                                    edited.frame_limit = limit;
                                }
                            }
                        });
                        // Ground details, surf, building activity and colour grade.
                        row(ui, "Scenery and building effects", |ui| {
                            on_off(ui, &mut edited.scenery)
                        });
                        row(ui, "Day and night cycle", |ui| {
                            on_off(ui, &mut edited.day_night_cycle)
                        });
                        note(ui, "Switch off for steady afternoon light.");
                        row(ui, "Fog of war", |ui| {
                            for (style, label) in [
                                (FogStyle::Clouds, "Clouds"),
                                (FogStyle::Atlas, "Atlas"),
                                (FogStyle::Shroud, "Shroud"),
                            ] {
                                if choice(ui, label, edited.fog_style == style) {
                                    edited.fog_style = style;
                                }
                            }
                        });
                        row(ui, "Move marker", |ui| {
                            for (style, label) in [
                                (MarkerStyle::Compass, "Compass"),
                                (MarkerStyle::Ripple, "Ripple"),
                            ] {
                                if choice(ui, label, edited.move_marker == style) {
                                    edited.move_marker = style;
                                }
                            }
                        });
                        row(ui, "Tips at match start", |ui| {
                            on_off(ui, &mut edited.show_tips)
                        });
                        row(ui, "Hints during a match", |ui| {
                            on_off(ui, &mut edited.show_hints)
                        });
                        // Into the quick save, in a single-player match.
                        let autosave = format!("Autosave ({AUTOSAVE_MINUTES} minutes)");
                        row(ui, &autosave, |ui| on_off(ui, &mut edited.autosave));
                        row(ui, "Debug readout (F3)", |ui| {
                            on_off(ui, &mut edited.show_debug)
                        });

                        // What the game tells its server (`telemetry.rs`).
                        section(ui, "Privacy");
                        row(ui, "Usage reports", |ui| {
                            on_off(ui, &mut edited.share_usage)
                        });
                        note(
                            ui,
                            "Match settings, performance, hardware, errors, and how \
                             matches go, linked by your device key hash to help \
                             improve the game.",
                        );
                        // What goes into the player's own history
                        // (`history.rs`).
                        row(ui, "Match history", |ui| {
                            on_off(ui, &mut edited.match_history)
                        });
                        note(
                            ui,
                            "Keep single-player matches in your profile's history, \
                             alongside multiplayer ones. Private from other players.",
                        );

                        // What only the downloaded game has: a window of its own,
                        // and versions to fall behind (the browser's is the newest).
                        if cfg!(not(target_arch = "wasm32")) {
                            section(ui, "Desktop app");
                            row(ui, "Fullscreen", |ui| on_off(ui, &mut edited.fullscreen));
                            row(ui, "Check for updates", |ui| {
                                on_off(ui, &mut edited.check_for_updates)
                            });
                        }
                    });
                let rows_height = rows.inner_rect.height();

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    let gap = (WIDTH - 2.0 * BUTTON_SIZE.x - 14.0) / 2.0;
                    ui.add_space(gap.max(0.0));
                    if theme::atlas_button(ui, "Defaults", BUTTON_SIZE, edited != edited.defaults())
                        .clicked()
                    {
                        edited = edited.defaults();
                    }
                    if theme::atlas_button_primary(ui, "Done", BUTTON_SIZE, true).clicked() {
                        menu.open = false;
                    }
                });
                ui.add_space(4.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("Changes apply and save straight away")
                            .size(12.0)
                            .color(palette::PARCHMENT_DIM),
                    );
                });
                rows_height
            });
            let around = plaque.response.rect.height() - plaque.inner;
            ctx.data_mut(|data| data.insert_temp(around_id, around));
            theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
        });

    if edited != *settings {
        *settings = edited;
    }
}

/// Gold accents for the stock egui slider.
fn style_controls(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    visuals.selection.bg_fill = palette::GOLD_DIM;
    visuals.slider_trailing_fill = true;
    visuals.widgets.inactive.bg_fill = palette::BUTTON_HOVER;
    visuals.widgets.inactive.fg_stroke.color = palette::PARCHMENT;
    visuals.widgets.hovered.bg_fill = palette::GOLD;
    visuals.widgets.active.bg_fill = palette::GOLD_BRIGHT;
    visuals.override_text_color = Some(palette::PARCHMENT);
}

fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(7.0);
    let galley = theme::display_galley(ui, title, 16.0, 1.5, palette::GOLD);
    let (rect, _) = ui.allocate_exact_size(vec2(WIDTH, 24.0), egui::Sense::hover());
    ui.painter().galley(
        rect.left_center() - vec2(0.0, galley.size().y / 2.0),
        galley,
        palette::GOLD,
    );
    let y = rect.bottom() - 1.0;
    ui.painter().line_segment(
        [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
        egui::Stroke::new(1.0_f32, theme::with_alpha(palette::GOLD_DIM, 120)),
    );
    ui.add_space(4.0);
}

fn row(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(LABEL_WIDTH, ROW_HEIGHT), egui::Sense::hover());
        ui.painter().text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(14.0),
            palette::PARCHMENT,
        );
        control(ui);
    });
}

/// A line or two of small print under a row, saying what it does.
fn note(ui: &mut egui::Ui, text: &str) {
    ui.add(
        egui::Label::new(
            egui::RichText::new(text)
                .size(12.0)
                .color(palette::PARCHMENT_DIM),
        )
        .wrap(),
    );
    ui.add_space(2.0);
}

/// A small toggle tile; returns true when clicked.
fn choice(ui: &mut egui::Ui, text: &str, selected: bool) -> bool {
    choice_sized(ui, text, selected, CHOICE)
}

fn choice_sized(ui: &mut egui::Ui, text: &str, selected: bool, size: egui::Vec2) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    theme::paint_card(ui.painter(), rect, response.hovered(), selected);
    let color = if selected {
        palette::GOLD_BRIGHT
    } else if response.hovered() {
        palette::PARCHMENT
    } else {
        palette::PARCHMENT_DIM
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        egui::FontId::proportional(12.5),
        color,
    );
    response.clicked()
}

fn on_off(ui: &mut egui::Ui, value: &mut bool) {
    if choice(ui, "On", *value) {
        *value = true;
    }
    if choice(ui, "Off", !*value) {
        *value = false;
    }
}

fn slider(ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>) {
    ui.spacing_mut().slider_width = WIDTH - LABEL_WIDTH - 70.0;
    ui.add(
        egui::Slider::new(value, range)
            .step_by(0.05)
            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
            .text_color(Color32::TRANSPARENT),
    );
}

/// Loudness as a whole percent. The stored level stays linear, from silent
/// to full, and changes only when the slider moves.
fn volume_slider(ui: &mut egui::Ui, value: &mut f32) {
    let mut percent = (*value * 100.0).round().clamp(0.0, 100.0);
    ui.spacing_mut().slider_width = WIDTH - LABEL_WIDTH - 70.0;
    let response = ui.add(
        egui::Slider::new(&mut percent, 0.0..=100.0)
            .integer()
            .suffix("%"),
    );
    if response.changed() {
        *value = (percent / 100.0).clamp(
            *Settings::VOLUME_RANGE.start(),
            *Settings::VOLUME_RANGE.end(),
        );
    }
}
