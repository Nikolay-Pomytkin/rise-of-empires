//! Main menu UI
//!
//! Title screen in the cartographer's atlas theme (see `theme.rs`).

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{vec2, Color32};

use super::theme::{self, palette};
use crate::game_state::GameState;

const BUTTON_SIZE: egui::Vec2 = egui::vec2(300.0, 46.0);
const UPDATE_BUTTON_SIZE: egui::Vec2 = egui::vec2(290.0, 42.0);
const BUTTON_GAP: f32 = 12.0;

pub fn ui_main_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    // Only the desktop build quits; the browser has nothing to exit to.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))] mut exit: MessageWriter<AppExit>,
    mut settings_menu: ResMut<crate::settings::SettingsMenu>,
    mut setup: ResMut<crate::game_state::GameSetupData>,
    empires: Option<Res<sim::EmpireData>>,
    mut settings: ResMut<crate::settings::Settings>,
    update: Res<crate::update::UpdateNotice>,
    keyboard: Res<ButtonInput<KeyCode>>,
    (mut account, mut account_panel): (
        ResMut<crate::account::Account>,
        ResMut<super::AccountPanel>,
    ),
) {
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };

    theme::paint_atlas_backdrop(ctx);
    let screen = ctx.screen_rect();
    let time = ctx.input(|input| input.time) as f32;

    egui::Area::new(egui::Id::new("main_menu"))
        .anchor(egui::Align2::CENTER_CENTER, vec2(0.0, 0.0))
        .show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                // Compass rose emblem, swaying slightly like a settling needle.
                let radius = (screen.height() * 0.075).clamp(34.0, 62.0);
                let (rose, _) = ui.allocate_exact_size(
                    vec2(radius * 2.0 + 4.0, radius * 2.0 + 4.0),
                    egui::Sense::hover(),
                );
                theme::paint_compass_rose(
                    ui.painter(),
                    rose.center(),
                    radius,
                    0.04 * (time * 0.7).sin(),
                );

                ui.add_space(14.0);
                paint_title(ui);
                ui.add_space(6.0);
                theme::paint_divider(ui, 380.0);
                ui.add_space(4.0);
                let tagline = theme::display_galley(
                    ui,
                    "Forge an empire across the ages",
                    14.0,
                    1.5,
                    palette::PARCHMENT_DIM,
                );
                let (rect, _) = ui.allocate_exact_size(tagline.size(), egui::Sense::hover());
                ui.painter()
                    .galley(rect.min, tagline, palette::PARCHMENT_DIM);
                ui.add_space(26.0);

                let plaque = theme::plaque_frame().show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = BUTTON_GAP;
                    ui.set_width(BUTTON_SIZE.x);

                    if theme::atlas_button(ui, "Play Game", BUTTON_SIZE, true).clicked() {
                        next_state.set(GameState::PlayMenu);
                    }
                    if theme::atlas_button(ui, "Quick Battle", BUTTON_SIZE, true).clicked() {
                        // Quick battle skips setup and goes straight to the
                        // game, leading a random empire.
                        if let Some(empires) = empires.as_deref() {
                            setup.choose_random_empire(empires);
                        }
                        next_state.set(GameState::InGame);
                    }
                    if theme::atlas_button(ui, "Tutorial", BUTTON_SIZE, true)
                        .on_hover_text("Learn to play: build a town and win a first fight")
                        .clicked()
                    {
                        start_tutorial(&mut setup, &mut settings, &mut next_state);
                    }
                    if theme::atlas_button(ui, "Multiplayer", BUTTON_SIZE, true).clicked() {
                        next_state.set(GameState::Multiplayer);
                    }
                    if theme::atlas_button(ui, "History", BUTTON_SIZE, true)
                        .on_hover_text("The matches you have played, and how they went")
                        .clicked()
                    {
                        next_state.set(GameState::History);
                    }
                    if theme::atlas_button(ui, "Settings", BUTTON_SIZE, true).clicked() {
                        settings_menu.open = true;
                    }
                    // In the browser there is nothing to exit to; offer the
                    // desktop app instead.
                    #[cfg(target_arch = "wasm32")]
                    {
                        let _ = &exit;
                        if theme::atlas_button(ui, "Desktop App", BUTTON_SIZE, true)
                            .on_hover_text("Download Rise of Empires for Windows or macOS")
                            .clicked()
                        {
                            open_downloads();
                        }
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    if theme::atlas_button(ui, "Exit", BUTTON_SIZE, true).clicked() {
                        exit.write(AppExit::Success);
                    }
                });
                theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
            });
        });

    // The account the history is kept to, in the corner.
    super::history_screen::account_chip(ctx, &mut account, &mut account_panel);

    // The first time the game starts, offer the tutorial; then, once, say
    // that it keeps a history of the matches played.
    if !settings.tutorial_offered {
        match super::tutorial::offer(ctx, &keyboard) {
            Some(true) => start_tutorial(&mut setup, &mut settings, &mut next_state),
            Some(false) => settings.tutorial_offered = true,
            None => {}
        }
    } else if !settings.history_notice_seen && !account_panel.is_open() {
        let (seen, policy) = super::tutorial::plaque(
            ctx,
            "Your match history",
            "The game now keeps a History of your matches, on the main menu: \
             multiplayer matches on the game's server, and the single-player \
             matches you play. Only you see it. Single-player history can be \
             switched off in Settings, under Privacy; the privacy policy says \
             what is kept and for how long.",
            ("Got it", "Privacy policy"),
        );
        if policy {
            super::account_panel::open_site_page(ctx, "privacy");
        }
        if seen || policy || keyboard.just_pressed(KeyCode::Escape) {
            settings.history_notice_seen = true;
        }
    }

    // Version, bottom centre.
    let painter = ctx.layer_painter(egui::LayerId::background());
    painter.text(
        screen.center_bottom() - vec2(0.0, 16.0),
        egui::Align2::CENTER_BOTTOM,
        concat!("Version ", env!("CARGO_PKG_VERSION")),
        egui::FontId::proportional(11.0),
        palette::PARCHMENT_DIM.gamma_multiply(0.7),
    );

    // A newer version is out (the desktop game checks: update.rs). In the
    // corner, where it is clear of the menu whatever the window's size.
    if let Some(version) = update.newer(&settings) {
        egui::Area::new(egui::Id::new("update_notice"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -20.0))
            .show(ctx, |ui| {
                let label = format!("Download version {version}");
                if theme::atlas_button_primary(ui, &label, UPDATE_BUTTON_SIZE, true)
                    .on_hover_text(
                        "A newer version of Rise of Empires is out.\n\
                         Opens its page in your browser.",
                    )
                    .clicked()
                {
                    ui.ctx()
                        .open_url(egui::OpenUrl::new_tab(crate::update::DOWNLOAD_URL));
                }
            });
    }
}

/// Start the tutorial's match, and never offer it again.
fn start_tutorial(
    setup: &mut crate::game_state::GameSetupData,
    settings: &mut crate::settings::Settings,
    next_state: &mut NextState<GameState>,
) {
    setup.start_tutorial();
    if !settings.tutorial_offered {
        settings.tutorial_offered = true;
    }
    next_state.set(GameState::InGame);
}

/// Open the website's download section in a new tab. The web game is served
/// from `/play/`, so the landing page is one level up.
#[cfg(target_arch = "wasm32")]
fn open_downloads() {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target("../#download", "_blank");
    }
}

/// "RISE of EMPIRES" with a soft drop shadow.
fn paint_title(ui: &mut egui::Ui) {
    let mut job = egui::text::LayoutJob::default();
    for (text, size) in [("RISE ", 56.0), ("of", 30.0), (" EMPIRES", 56.0)] {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                font_id: theme::display_font(ui.ctx(), size),
                color: palette::GOLD_BRIGHT,
                extra_letter_spacing: 4.0,
                valign: egui::Align::Center,
                ..Default::default()
            },
        );
    }
    let galley = ui.painter().layout_job(job);
    let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    let shadow = Color32::from_black_alpha(170);
    ui.painter()
        .galley_with_override_text_color(rect.min + vec2(0.0, 3.0), galley.clone(), shadow);
    ui.painter().galley(rect.min, galley, palette::GOLD_BRIGHT);
}
