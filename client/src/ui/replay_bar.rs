//! Replay controls replace orders in the command panel.
//! Restart, pause, adjust the speed, seek along the timeline or change
//! which player the match is seen through.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, Rect, Stroke};
use shared::PlayerId;

use super::graphs::clock;
use super::theme::{self, palette};
use crate::session::{MatchRoster, SeatKind, SimSession};

const BUTTON_HEIGHT: f32 = 28.0;
const GAP: f32 = 6.0;
const TIMELINE_HEIGHT: f32 = 24.0;
const SPEED_WORDS: [&str; 5] = ["½×", "1×", "2×", "4×", "8×"];
const SPEED_ABOUT: [&str; 5] = [
    "Half speed",
    "As fast as it was played",
    "Twice as fast",
    "Four times as fast",
    "Eight times as fast",
];

#[allow(clippy::too_many_arguments)]
pub fn ui_replay_bar(
    mut contexts: EguiContexts,
    mut session: NonSendMut<SimSession>,
    mut selection: ResMut<crate::input::SelectionState>,
    mut fog: Option<ResMut<crate::fog::FogOfWar>>,
    mut roster: ResMut<MatchRoster>,
    mut setup: ResMut<crate::game_state::GameSetupData>,
    mut camera: ResMut<crate::camera::CameraHome>,
    empires: Option<Res<sim::EmpireData>>,
    settings: Res<crate::settings::Settings>,
    state: Res<State<crate::game_state::GameState>>,
) {
    // Behind the pause menu they are only shown.
    let held = *state.get() == crate::game_state::GameState::Paused;
    let Some(playback) = session.watching.as_ref() else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let rate = playback.tick_rate() as u64;
    let end = playback.end_tick();
    let seconds = |tick: u64| (tick / rate).min(u64::from(u32::MAX)) as u32;
    let jump = session.jump_reached();
    let now = jump.map_or(session.tick(), |(now, _)| now);
    let (paused, speed, broken, whole_map) = (
        playback.paused,
        playback.speed,
        playback.broken,
        playback.whole_map,
    );
    let version = playback.version().to_owned();
    let viewed = session.player;
    let viewer = playback.viewer;
    // Who can be watched: every player, by name; the one whose history the
    // replay came from as "you".
    let players: Vec<(PlayerId, String)> = roster
        .seats
        .iter()
        .map(|seat| {
            let name = match seat.kind {
                SeatKind::Computer(_) => format!("{} (computer)", seat.empire),
                _ if seat.name.is_empty() => seat.empire.clone(),
                _ => seat.name.clone(),
            };
            let name = if seat.player == viewer {
                format!("{name} (you)")
            } else {
                name
            };
            (seat.player, name)
        })
        .collect();

    let mut restart = false;
    let mut pause = None;
    let mut new_speed = None;
    let mut seek = None;
    let mut view = None;
    let mode = settings.hud_layout;
    let section = super::bar_layout(ctx.viewport_rect(), &settings).commands;
    super::hud_bar::show_panel(ctx, "replay_controls", section, mode, |ui, width| {
        if held {
            ui.disable();
        }
        ui.spacing_mut().item_spacing = vec2(GAP, 3.);
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .min_scrolled_height(0.)
            .show(ui, |ui| {
                let width = width.min(ui.available_width());
                // The heading, and how far the replay has come.
                let (row, _) = ui.allocate_exact_size(vec2(width, 22.0), egui::Sense::hover());
                if width > 200. {
                    let galley = theme::display_galley(ui, "Replay", 15.0, 1.5, palette::GOLD);
                    ui.painter().galley(
                        row.left_center() - vec2(0.0, galley.size().y / 2.0),
                        galley,
                        palette::GOLD,
                    );
                }
                ui.painter().text(
                    row.right_center(),
                    egui::Align2::RIGHT_CENTER,
                    format!("{} / {}", clock(seconds(now)), clock(seconds(end))),
                    egui::FontId::proportional(13.5),
                    palette::PARCHMENT,
                );
                // In a narrow card put the five speeds below Restart and Pause.
                let (main, small) = if width < 324. {
                    ((width - GAP) * 0.5, (width - 4. * GAP) / 5.)
                } else {
                    let unit = (width - 6. * GAP) / 9.;
                    (2. * unit, unit)
                };
                let main = vec2(main.floor(), BUTTON_HEIGHT);
                let small = vec2(small.floor().max(24.), BUTTON_HEIGHT);
                ui.horizontal_wrapped(|ui| {
                    if theme::atlas_button(ui, "Restart", main, jump.is_none())
                        .on_hover_text("From the start of the match")
                        .clicked()
                    {
                        restart = true;
                    }
                    let word = if paused { "Play" } else { "Pause" };
                    let can = jump.is_none() && broken.is_none() && now < end;
                    if theme::atlas_button(ui, word, main, can).clicked() {
                        pause = Some(!paused);
                    }
                    for (index, word) in SPEED_WORDS.iter().enumerate() {
                        let lit = index == speed;
                        let button = if lit {
                            theme::atlas_button_primary(ui, word, small, true)
                        } else {
                            theme::atlas_button(ui, word, small, true)
                        }
                        .on_hover_text(SPEED_ABOUT[index]);
                        if button.clicked() && !lit {
                            new_speed = Some(index);
                        }
                    }
                });
                seek = timeline(ui, width, now, end, broken, jump, &seconds);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Seen by")
                            .size(13.0)
                            .color(palette::PARCHMENT_DIM),
                    );
                    let shown = if whole_map {
                        "Whole map".to_owned()
                    } else {
                        players
                            .iter()
                            .find(|(player, _)| *player == viewed)
                            .map_or_else(|| "Whole map".to_owned(), |(_, name)| name.clone())
                    };
                    egui::ComboBox::from_id_salt("replay_view")
                        .selected_text(shown)
                        .truncate()
                        .width((ui.available_width() - 4.0).max(80.0))
                        .show_ui(ui, |ui| {
                            if ui.selectable_label(whole_map, "Whole map").clicked() {
                                view = Some(None);
                            }
                            for (player, name) in &players {
                                let lit = !whole_map && *player == viewed;
                                if ui.selectable_label(lit, name).clicked() {
                                    view = Some(Some(*player));
                                }
                            }
                        })
                        .response
                        .on_hover_text("The whole map, or the match as one player saw it");
                });
                if let Some(note) = note(now, end, broken, jump, &version, &seconds) {
                    let line = ui.label(egui::RichText::new(&note.line).size(13.0).color(
                        if broken.is_some() {
                            palette::DANGER
                        } else {
                            palette::PARCHMENT
                        },
                    ));
                    if let Some(more) = &note.more {
                        line.on_hover_text(more);
                    }
                }
            });
    });

    if restart {
        session.restart_replay();
    }
    if let Some(playback) = session.watching.as_mut() {
        if let Some(paused) = pause {
            playback.paused = paused;
        }
        if let Some(speed) = new_speed {
            playback.speed = speed;
        }
    }
    if let Some(tick) = seek {
        session.seek_replay(tick);
    }
    if let Some(view) = view {
        let no_empires = sim::EmpireData::default();
        crate::replay::look_as(
            view,
            &mut session,
            &mut selection,
            fog.as_deref_mut(),
            &mut roster,
            &mut setup,
            &mut camera,
            empires.as_deref().unwrap_or(&no_empires),
        );
    }
}

/// The match from start to end: how far the replay has come, where it
/// stopped if it did, and where a jump is going. Clicked or dragged to,
/// the tick to go to.
fn timeline(
    ui: &mut egui::Ui,
    width: f32,
    now: u64,
    end: u64,
    broken: Option<u64>,
    jump: Option<(u64, u64)>,
    seconds: &dyn Fn(u64) -> u32,
) -> Option<u64> {
    let (rect, response) =
        ui.allocate_exact_size(vec2(width, TIMELINE_HEIGHT), egui::Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let track = Rect::from_center_size(rect.center(), vec2(rect.width() - 8.0, 8.0));
    let share = |tick: u64| (tick as f32 / end.max(1) as f32).clamp(0.0, 1.0);
    let x = |tick: u64| track.left() + track.width() * share(tick);
    painter.rect_filled(track, 4.0, Color32::from_black_alpha(140));
    painter.rect_filled(
        Rect::from_min_max(track.min, pos2(x(now), track.max.y)),
        4.0,
        palette::GOLD_DIM,
    );
    // No further than where it stopped.
    let stop = broken.unwrap_or(end);
    if let Some(broken) = broken {
        painter.line_segment(
            [
                pos2(x(broken), rect.top() + 4.0),
                pos2(x(broken), rect.bottom() - 4.0),
            ],
            Stroke::new(2.0_f32, palette::DANGER),
        );
    }
    if let Some((_, target)) = jump {
        painter.circle_stroke(
            pos2(x(target), track.center().y),
            6.0,
            Stroke::new(1.5_f32, palette::GOLD),
        );
    }
    painter.circle_filled(pos2(x(now), track.center().y), 6.0, palette::GOLD_BRIGHT);

    let pointer = response.interact_pointer_pos().or(response.hover_pos())?;
    let along = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0);
    let tick = ((along * end as f32) as u64).min(stop);
    if response.hovered() || response.dragged() {
        painter.line_segment(
            [
                pos2(x(tick), rect.top() + 2.0),
                pos2(x(tick), rect.bottom() - 2.0),
            ],
            Stroke::new(1.0_f32, palette::PARCHMENT),
        );
        response.clone().on_hover_text(clock(seconds(tick)));
    }
    (response.clicked() || response.drag_stopped()).then_some(tick)
}

/// What the controls say under the timeline: a line, and more about it
/// for the pointer.
#[derive(Debug, PartialEq)]
struct Note {
    line: String,
    more: Option<String>,
}

/// A note, when there is something to say.
fn note(
    now: u64,
    end: u64,
    broken: Option<u64>,
    jump: Option<(u64, u64)>,
    version: &str,
    seconds: &dyn Fn(u64) -> u32,
) -> Option<Note> {
    if let Some((_, target)) = jump {
        return Some(Note {
            line: format!("Going to {}…", clock(seconds(target))),
            more: None,
        });
    }
    match broken {
        Some(0) => Some(Note {
            line: "This version can't play this replay.".to_owned(),
            more: Some(format!(
                "It was recorded on version {version}, and the world this version of the \
                 game makes from it is another. A replay plays only until an update changes \
                 the game's rules or its maps."
            )),
        }),
        Some(at) => Some(Note {
            line: format!("The replay stops at {}.", clock(seconds(at))),
            more: Some(format!(
                "From this point this version of the game plays the match differently from \
                 version {version}, which recorded it. A replay plays only until an update \
                 changes the game's rules."
            )),
        }),
        None if now >= end => Some(Note {
            line: "The end of the match.".to_owned(),
            more: None,
        }),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_say_why_a_replay_stopped() {
        let seconds = |tick: u64| (tick / 20) as u32;
        assert_eq!(note(10, 100, None, None, "0.8.0", &seconds), None);
        let ended = note(100, 100, None, None, "0.8.0", &seconds).unwrap();
        assert_eq!(ended.line, "The end of the match.");
        let stopped = note(1_200, 4_000, Some(1_200), None, "0.8.0", &seconds).unwrap();
        assert_eq!(stopped.line, "The replay stops at 1:00.");
        assert!(stopped.more.unwrap().contains("version 0.8.0"));
        let never = note(0, 4_000, Some(0), None, "0.8.0", &seconds).unwrap();
        assert!(never.line.contains("can't play"), "{}", never.line);
        assert!(never.more.unwrap().contains("version 0.8.0"));
        let going = note(0, 4_000, None, Some((10, 2_400)), "0.8.0", &seconds).unwrap();
        assert_eq!(going.line, "Going to 2:00…");
    }
}
