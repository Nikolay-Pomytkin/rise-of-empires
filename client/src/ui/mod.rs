//! UI systems using bevy_egui

mod account_panel;
mod battle;
mod build_icons;
mod chat;
mod city_labels;
mod clips;
mod command_card;
mod console;
mod cost;
mod debug_overlay;
mod download;
mod empires_panel;
mod event_log;
mod feedback;
mod fullscreen;
mod goals_panel;
mod graphs;
mod group_tabs;
mod guide_card;
mod hints;
mod hud_bar;
mod idle_buttons;
mod land_race;
mod leader_medallion;
mod limits;
mod loading_note;
mod loot_text;
mod main_menu;
mod match_settings;
mod minimap;
pub(crate) mod motion;
mod multiplayer;
mod pause_menu;
mod planning;
mod play_menu;
mod profile_screen;
mod replay_bar;
mod resources;
mod saves;
mod score;
mod selection;
mod settings_menu;
mod tech_icons;
pub mod theme;

/// The strategic campaign lives outside the UI module and uses the same
/// paintings, controls and ruler plaque as Play Game and the battle HUD.
pub(crate) mod crown {
    pub(crate) use super::leader_medallion::{bonus_lines, empire_bonus_lines, show as ruler};
    pub(crate) use super::main_menu::{Gallery, Scene};
    pub(crate) use super::play_menu::{
        card_surface,
        frame::{action_button, button as control, heading, notice, title},
        segments, toggle, Art,
    };
    pub(crate) use super::top_bar::paint_strip;
}
mod tips;
pub(crate) mod tooltip;
mod top_bar;
mod tracker;
pub mod tutorial;
mod unit_icons;
mod workplace_label;

pub use account_panel::AccountPanel;
pub use battle::*;
#[cfg(any(target_arch = "wasm32", test))]
pub use build_icons::first_files as first_build_icons;
pub use build_icons::BuildIcons;
pub use chat::{close_chat, ChatBox};
pub use command_card::*;
pub use console::*;
pub use debug_overlay::*;
pub use empires_panel::*;
#[cfg(test)]
pub(crate) use event_log::track_events;
pub use event_log::EventLog;
pub(crate) use feedback::Feedback;
pub use hud_bar::*;
pub use minimap::*;
pub use multiplayer::*;
pub use pause_menu::*;
#[cfg(test)]
pub(crate) use profile_screen::read_replay;
pub use profile_screen::ProfileScreen;
pub use saves::{saves_closed, SavesMenu};
pub use selection::*;
use settings_menu::ui_settings_menu;
pub use tech_icons::TechIcons;
pub use tips::Tips;
pub(crate) use top_bar::top_bar_depth;
#[cfg(any(target_arch = "wasm32", test))]
pub use unit_icons::first_files as first_unit_icons;

#[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
pub(crate) use tips::suppress_for_capture as suppress_tips_for_capture;
pub use tracker::{Pin, Pins};
pub use tutorial::Tutorial;
pub use unit_icons::UnitIcons;

use bevy::prelude::*;
use bevy_egui::EguiPrimaryContextPass;

use crate::game_state::GameState;
use crate::settings::{debug_enabled, settings_closed};

/// Whether the pointer is over interface that takes clicks.
///
/// egui registers a full-screen background layer every pass, and counts the
/// pointer as over the interface there unless a root `Ui` has claimed the
/// empty space. This client draws with [`egui::Area`] and never builds that
/// root. The background layer is the map: empty space, and labels that do
/// not take the pointer ([`theme::map_label`]), let clicks through. A panel
/// is a layer above that.
pub fn pointer_over_ui(ctx: &bevy_egui::egui::Context) -> bool {
    let Some(pos) = ctx.input(|input| input.pointer.interact_pos()) else {
        return false;
    };
    takes_clicks(ctx, pos)
}

/// Whether interface that takes clicks lies over the map at `pos`.
fn takes_clicks(ctx: &bevy_egui::egui::Context, pos: bevy_egui::egui::Pos2) -> bool {
    ctx.layer_id_at(pos)
        .is_some_and(|layer| layer.order != bevy_egui::egui::Order::Background)
}

/// Whether a panel covers the map at `share` of the way across and down the
/// window, so that what stands there can't be seen or clicked.
pub(crate) fn covers(ctx: &bevy_egui::egui::Context, share: Vec2) -> bool {
    let window = ctx.viewport_rect();
    takes_clicks(
        ctx,
        window.lerp_inside(bevy_egui::egui::vec2(share.x, share.y)),
    )
}

/// The pointer is over interface, or egui is dragging one of its widgets.
/// A button held down over the map still belongs to the map.
pub fn ui_wants_pointer(ctx: &bevy_egui::egui::Context) -> bool {
    ctx.egui_is_using_pointer()
        || (pointer_over_ui(ctx) && !ctx.input(|input| input.pointer.any_down()))
}

/// A click-only modal does not automatically take keyboard focus. Do not
/// let commands such as Delete reach the match underneath a report.
pub(crate) fn blocks_shortcuts(ctx: &bevy_egui::egui::Context) -> bool {
    ctx.egui_wants_keyboard_input() || ctx.memory(|m| m.top_modal_layer().is_some())
}

/// Tab goes through whatever egui could click, and what it comes to has the
/// keyboard from then on: every key of the match, the camera's too, would do
/// nothing until the next click. So over the map only a line being typed keeps
/// it, and a screen in front of the match, which is worked with the keys.
pub(crate) fn keep_the_keys(mut contexts: bevy_egui::EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if ctx.text_edit_focused() || ctx.memory(|m| m.top_modal_layer().is_some()) {
        return;
    }
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
}

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        forget_between_matches(app);
        app.init_resource::<PauseMenuState>()
            .add_systems(PreUpdate, keep_the_keys.run_if(in_state(GameState::InGame)))
            .add_systems(OnEnter(GameState::InGame), pause_menu::prepare)
            .add_systems(
                OnEnter(GameState::MainMenu),
                pause_menu::prepare
                    .run_if(|settings: Res<crate::settings::Settings>| !settings.tutorial_offered),
            )
            // The Save Game and Load Game screens, over the pause menu or
            // the match setup screen.
            .init_resource::<SavesMenu>()
            .add_systems(
                EguiPrimaryContextPass,
                saves::ui_saves_menu
                    .run_if(in_state(GameState::Paused).or_else(in_state(GameState::GameSetup))),
            )
            .add_systems(OnExit(GameState::Paused), saves::close_saves_menu)
            .add_systems(OnExit(GameState::GameSetup), saves::close_saves_menu)
            .add_systems(
                Startup,
                (
                    build_icons::load_build_icons,
                    tech_icons::load_tech_icons,
                    unit_icons::load_unit_icons,
                ),
            )
            .init_resource::<BattleNews>()
            .init_resource::<MapPicture>()
            // News of the war, from the snapshots.
            .add_systems(
                Update,
                watch_the_war
                    .after(crate::session::drive_sim)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            )
            .add_systems(
                EguiPrimaryContextPass,
                ui_match_end
                    .run_if(in_state(GameState::InGame).and_then(crate::dev_capture::end_allowed)),
            )
            .init_resource::<Feedback>()
            .add_systems(Update, feedback::update)
            .add_systems(OnExit(GameState::MainMenu), feedback::close)
            .add_systems(OnExit(GameState::Paused), feedback::close)
            .add_systems(
                EguiPrimaryContextPass,
                feedback::show
                    .after(main_menu::ui_main_menu)
                    .after(ui_pause_menu)
                    .run_if(in_state(GameState::MainMenu).or_else(in_state(GameState::Paused))),
            )
            .init_resource::<DevConsole>()
            .add_systems(Update, console::poll_feedback)
            // How fast a match is drawn, for the debug readout.
            .init_resource::<FrameTimes>()
            .add_systems(Update, note_frame)
            .init_resource::<event_log::EventLog>()
            .init_resource::<loot_text::LootText>()
            // What happened since the last snapshot, for the event log.
            .add_systems(
                Update,
                event_log::track_events
                    .after(crate::session::drive_sim)
                    .after(crate::cities::update_city_names)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            )
            .add_systems(OnEnter(GameState::MainMenu), event_log::reset_event_log)
            .add_systems(OnEnter(GameState::MainMenu), loot_text::reset_loot_text)
            .add_systems(OnEnter(GameState::Multiplayer), event_log::reset_event_log)
            .add_systems(OnEnter(GameState::Multiplayer), loot_text::reset_loot_text)
            .add_systems(OnEnter(GameState::GameSetup), event_log::reset_event_log)
            .add_systems(OnEnter(GameState::GameSetup), loot_text::reset_loot_text)
            .add_systems(Update, toggle_console.run_if(in_state(GameState::InGame)))
            // The goals panel (G).
            .init_resource::<goals_panel::GoalsPanel>()
            .add_systems(
                Update,
                goals_panel::toggle_goals_panel.run_if(in_state(GameState::InGame)),
            )
            .add_systems(OnEnter(GameState::MainMenu), goals_panel::close_goals_panel)
            // A multiplayer match is left for its lobby, not the main menu.
            .add_systems(
                OnEnter(GameState::Multiplayer),
                goals_panel::close_goals_panel,
            )
            // Pinned goals and buildings: met ones go, with a notice.
            .init_resource::<Pins>()
            .add_systems(
                Update,
                tracker::settle_pins
                    .after(watch_the_war)
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            )
            .add_systems(OnEnter(GameState::MainMenu), tracker::clear_pins)
            .add_systems(OnEnter(GameState::Multiplayer), tracker::clear_pins)
            .add_systems(OnExit(GameState::InGame), close_console)
            // Tips at the start of a match.
            .init_resource::<Tips>()
            .add_systems(
                Update,
                tips::offer_tips.run_if(
                    in_state(GameState::InGame).and_then(crate::dev_capture::not_capturing),
                ),
            )
            .add_systems(OnEnter(GameState::MainMenu), tips::reset_tips)
            .add_systems(OnEnter(GameState::Multiplayer), tips::reset_tips)
            .add_systems(OnEnter(GameState::GameSetup), tips::reset_tips)
            .add_systems(
                EguiPrimaryContextPass,
                tips::ui_tips
                    .after(tracker::ui_tracker)
                    .after(goals_panel::ui_goals_panel)
                    .run_if(
                        in_state(GameState::InGame).and_then(crate::dev_capture::not_capturing),
                    ),
            )
            // The tutorial, in its own match.
            .init_resource::<Tutorial>()
            .add_systems(
                Update,
                tutorial::track_tutorial
                    .after(crate::session::drive_sim)
                    // The last step ends on the victory it has just told.
                    .after(watch_the_war)
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(OnEnter(GameState::MainMenu), tutorial::reset_tutorial)
            .add_systems(OnEnter(GameState::Multiplayer), tutorial::reset_tutorial)
            .add_systems(OnEnter(GameState::GameSetup), tutorial::reset_tutorial)
            .add_systems(
                EguiPrimaryContextPass,
                tutorial::ui_tutorial
                    .after(tracker::ui_tracker)
                    .after(goals_panel::ui_goals_panel)
                    .run_if(in_state(GameState::InGame)),
            )
            .add_systems(
                EguiPrimaryContextPass,
                tutorial::guidance::ui_guidance
                    .after(planning::placement_prompt)
                    .run_if(in_state(GameState::InGame)),
            )
            // The town a later part starts from, before its match begins.
            .add_plugins(tutorial::TownPlugin)
            .add_systems(OnEnter(GameState::Preparing), loading_note::take_painting)
            .add_systems(
                EguiPrimaryContextPass,
                loading_note::ui_town_note.run_if(in_state(GameState::Preparing)),
            )
            // Hints when something happens in a match that they explain.
            .init_resource::<hints::Hints>()
            .add_systems(
                Update,
                hints::watch_for_hints
                    .after(crate::session::drive_sim)
                    .after(watch_the_war)
                    .run_if(
                        in_state(GameState::InGame).and_then(crate::dev_capture::not_capturing),
                    ),
            )
            .add_systems(OnEnter(GameState::MainMenu), hints::reset_hints)
            .add_systems(OnEnter(GameState::Multiplayer), hints::reset_hints)
            .add_systems(OnEnter(GameState::GameSetup), hints::reset_hints)
            .add_systems(
                EguiPrimaryContextPass,
                hints::ui_hints
                    .after(tracker::ui_tracker)
                    .after(goals_panel::ui_goals_panel)
                    .run_if(
                        in_state(GameState::InGame).and_then(crate::dev_capture::not_capturing),
                    ),
            )
            .init_resource::<ChatBox>()
            .add_systems(OnExit(GameState::InGame), close_chat)
            .init_resource::<MultiplayerScreen>()
            // Multiplayer: connect, then find or host a lobby
            .add_systems(OnEnter(GameState::Multiplayer), open_multiplayer_screen)
            .add_systems(
                EguiPrimaryContextPass,
                ui_multiplayer.run_if(in_state(GameState::Multiplayer)),
            )
            // The Profile page: the account and its match history. The
            // account's steps are also a panel over the Multiplayer screen.
            .init_resource::<ProfileScreen>()
            .init_resource::<AccountPanel>()
            .add_systems(
                OnEnter(GameState::MainMenu),
                profile_screen::go_on_to_profile,
            )
            .add_systems(
                OnEnter(GameState::Profile),
                profile_screen::open_profile_screen,
            )
            .add_systems(
                OnExit(GameState::Profile),
                (
                    profile_screen::close_profile_screen,
                    account_panel::close_account_panel,
                ),
            )
            .add_systems(
                OnExit(GameState::Multiplayer),
                (account_panel::close_account_panel, multiplayer::release),
            )
            .add_systems(
                EguiPrimaryContextPass,
                profile_screen::ui_profile_screen.run_if(in_state(GameState::Profile)),
            )
            // A replay's controls, while one is watched (behind the pause
            // menu too, like the command card they stand in for).
            .add_systems(
                EguiPrimaryContextPass,
                replay_bar::ui_replay_bar
                    .run_if(in_state(GameState::InGame).or_else(in_state(GameState::Paused))),
            )
            .add_systems(
                EguiPrimaryContextPass,
                account_panel::ui_account_panel
                    .after(ui_multiplayer)
                    .after(profile_screen::ui_profile_screen)
                    .run_if(in_state(GameState::Multiplayer).or_else(in_state(GameState::Profile))),
            )
            // Menu fonts (installed once; active from the next egui pass)
            .add_systems(
                EguiPrimaryContextPass,
                (theme::install_menu_fonts, clips::install),
            )
            .init_resource::<main_menu::Gallery>()
            // Hand the menu painting to the opening wait. The HUD never
            // needs to download its own copy or keep one during play.
            .init_resource::<loading_note::Backdrop>()
            .add_systems(OnEnter(GameState::InGame), loading_note::take_painting)
            .add_systems(
                Update,
                loading_note::release_painting.after(crate::render::load_match_cultures),
            )
            .add_systems(OnEnter(GameState::Multiplayer), pause_menu::prepare)
            .add_systems(OnEnter(GameState::Profile), pause_menu::prepare)
            .add_systems(OnEnter(GameState::Conquest), pause_menu::prepare)
            // Main menu (only in MainMenu state)
            .add_systems(
                EguiPrimaryContextPass,
                // (Not for the moment a saved match passes through here on
                // its way in from another match: see `save_load`.)
                main_menu::ui_main_menu.run_if(
                    in_state(GameState::MainMenu)
                        .and_then(crate::save_load::not_loading)
                        .and_then(profile_screen::not_heading_to_profile),
                ),
            )
            .add_systems(
                OnEnter(GameState::GameSetup),
                (play_menu::prepare, pause_menu::prepare),
            )
            .add_systems(OnExit(GameState::GameSetup), play_menu::release)
            .add_systems(
                EguiPrimaryContextPass,
                play_menu::show
                    .before(saves::ui_saves_menu)
                    .run_if(in_state(GameState::GameSetup).and_then(saves_closed)),
            )
            // Pause menu (only in Paused state)
            .add_systems(
                EguiPrimaryContextPass,
                ui_pause_menu.run_if(
                    in_state(GameState::Paused)
                        .and_then(crate::save_load::not_loading)
                        .and_then(settings_closed)
                        .and_then(saves_closed),
                ),
            )
            // Settings, over the main menu or the pause menu.
            .add_systems(
                EguiPrimaryContextPass,
                ui_settings_menu
                    .after(main_menu::ui_main_menu)
                    .after(ui_pause_menu)
                    .run_if(in_state(GameState::MainMenu).or_else(in_state(GameState::Paused))),
            )
            // In-game UI (in InGame or Paused state - so it shows behind pause menu)
            .add_systems(
                EguiPrimaryContextPass,
                (
                    top_bar::ui_top_bar,
                    event_log::ui_event_log,
                    ui_empires_panel
                        .after(tips::ui_tips)
                        .after(tutorial::ui_tutorial)
                        .after(hints::ui_hints),
                    goals_panel::ui_goals_panel.after(top_bar::ui_top_bar),
                    tracker::ui_tracker.after(top_bar::ui_top_bar),
                    ui_selection_panel,
                    workplace_label::ui_workplace_labels,
                    city_labels::ui_city_labels,
                    loot_text::ui_loot_text,
                    ui_command_card,
                    land_race::ui_land_countdown
                        .after(top_bar::ui_top_bar)
                        .before(planning::placement_prompt),
                    planning::placement_prompt
                        .after(ui_command_card)
                        .after(tutorial::ui_tutorial),
                    ui_minimap,
                    loading_note::ui_loading_note,
                    group_tabs::ui_group_tabs,
                    ui_connection_banner,
                    ui_battle_news.after(planning::placement_prompt),
                    ui_assimilating_labels,
                    ui_debug_overlay.run_if(debug_enabled),
                )
                    .run_if(
                        in_state(GameState::InGame)
                            .or_else(in_state(GameState::Paused))
                            .and_then(crate::dev_capture::hud_allowed),
                    ),
            )
            // The browser's full screen toggle, over every screen.
            .add_systems(EguiPrimaryContextPass, fullscreen::ui_fullscreen)
            // Developer console (~), over the map.
            .add_systems(
                EguiPrimaryContextPass,
                ui_console.run_if(in_state(GameState::InGame)),
            )
            // Multiplayer chat (Enter), over the map.
            .add_systems(
                EguiPrimaryContextPass,
                chat::ui_chat.run_if(in_state(GameState::InGame)),
            )
            // What the rare site under the pointer is.
            .add_systems(
                EguiPrimaryContextPass,
                crate::rare_sites::ui_rare_site_tooltip.run_if(in_state(GameState::InGame)),
            );
    }
}
