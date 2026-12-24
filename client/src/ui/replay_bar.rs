//! Replay controls replace orders in the command panel.
//!
//! The bar pauses, sets the speed ([`crate::replay::SPEEDS`]), restarts,
//! jumps along the match and chooses whose eyes it is seen through. Seeking
//! is real: ahead runs the sim, back starts over. A replay that never starts
//! (`broken` at tick 0) has no timeline to drag.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke};
use shared::PlayerId;

use super::graphs::clock;
use super::theme::{self, palette};
use super::top_bar::IVORY;
use crate::session::{MatchRoster, SeatKind, SimSession};
use crate::settings::HudLayout;

const HEAD: f32 = 18.0;
const GAP: f32 = 5.0;
const BUTTON: f32 = 28.0;
const TIMELINE_H: f32 = 22.0;
const VIEWER_H: f32 = 26.0;
/// A line under the controls: that the replay is over, or what stopped it.
const NOTE_H: f32 = 22.0;
/// Play and Restart keep their words at this width.
const MAIN: f32 = 78.0;
const CHIP_MIN: f32 = 28.0;
/// A transport button this wide shows its word beside the mark.
const WORD_AT: f32 = 72.0;

const SPEED_N: usize = 5;
const SPEED_WORDS: [&str; SPEED_N] = ["½×", "1×", "2×", "4×", "8×"];
const SPEED_ABOUT: [&str; SPEED_N] = [
    "Half speed",
    "As fast as it was played",
    "Twice as fast",
    "Four times as fast",
    "Eight times as fast",
];

/// What the bar shows. Built from the replay being watched.
#[derive(Clone, Debug, PartialEq)]
struct ReplayView {
    /// Tick on screen. During a jump, how far that jump has reached.
    now: u64,
    end: u64,
    rate: u32,
    paused: bool,
    /// Index into [`crate::replay::SPEEDS`].
    speed: usize,
    /// First tick this version of the game diverges, if it stopped.
    broken: Option<u64>,
    /// `(reached, target)` while a jump is still running.
    jump: Option<(u64, u64)>,
    whole_map: bool,
    version: String,
    /// The player the match is currently seen as.
    viewed: PlayerId,
    /// Seat labels, already including "(you)" and "(computer)".
    players: Vec<(PlayerId, String)>,
}

/// What the bar was asked to do this frame. Empty fields mean no change.
#[derive(Clone, Debug, Default, PartialEq)]
struct ReplayAction {
    restart: bool,
    /// `Some(true)` holds the replay. `Some(false)` lets it play.
    pause: Option<bool>,
    speed: Option<usize>,
    seek: Option<u64>,
    /// `Some(None)` is the whole map. `Some(Some(player))` watches as that player.
    eyes: Option<Option<PlayerId>>,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    play: Rect,
    restart: Rect,
    speeds: [Rect; SPEED_N],
    timeline: Rect,
    viewer: Rect,
    /// Bottom of the controls, before the note.
    height: f32,
}

pub(super) enum Mark {
    Play,
    Pause,
    Restart,
}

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
    // Behind the pause menu the match is already held. The bar stays up,
    // like the command card it stands in for, and takes no input.
    let held = *state.get() == crate::game_state::GameState::Paused;
    let jump = session.jump_reached();
    let now = jump.map_or(session.tick(), |(now, _)| now);
    let viewed = session.player;
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let Some(playback) = session.watching.as_ref() else {
        return;
    };
    let viewer = playback.viewer;
    let players = roster
        .seats
        .iter()
        .map(|seat| {
            (
                seat.player,
                watched_name(seat.kind, &seat.name, &seat.empire, seat.player == viewer),
            )
        })
        .collect();
    let view = ReplayView {
        now,
        end: playback.end_tick(),
        rate: playback.tick_rate(),
        paused: playback.paused,
        speed: playback.speed,
        broken: playback.broken,
        jump,
        whole_map: playback.whole_map,
        version: playback.version().to_owned(),
        viewed,
        players,
    };
    let mode = settings.hud_layout;
    let section = super::bar_layout(ctx.viewport_rect(), &settings).commands;
    let action = stage(ctx, panel(section, mode), mode, &view, held);

    if action.restart {
        session.restart_replay();
    }
    if let Some(playback) = session.watching.as_mut() {
        if let Some(paused) = action.pause {
            playback.paused = paused;
        }
        if let Some(speed) = action.speed {
            playback.speed = speed;
        }
    }
    if let Some(tick) = action.seek {
        session.seek_replay(tick);
    }
    if let Some(eyes) = action.eyes {
        let no_empires = sim::EmpireData::default();
        crate::replay::look_as(
            eyes,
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

/// The replay bar's part of the menu's place: a floating panel is no taller
/// than the controls and the note under them.
fn panel(section: Rect, mode: HudLayout) -> Rect {
    if mode == HudLayout::Classic {
        return section;
    }
    let margin = super::hud_bar::WELL_MARGIN;
    let controls = layout(section.width() - 2.0 * margin.x).height;
    let height = controls + NOTE_H + 2.0 * margin.y;
    section.with_min_y(section.top().max(section.bottom() - height))
}

/// Draw the replay bar in `section` and report what was asked.
///
/// `held` is the pause menu: the bar is shown and takes no input. A
/// windowless harness can call this with the command well from
/// `bar_layout` and a [`ReplayView`]; it does not need a match running.
fn stage(
    ctx: &egui::Context,
    section: Rect,
    mode: HudLayout,
    view: &ReplayView,
    held: bool,
) -> ReplayAction {
    let mut action = ReplayAction::default();
    super::hud_bar::show_panel(ctx, "replay_controls", section, mode, |ui, width| {
        if held {
            ui.disable();
        }
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        action = show_body(ui, width, view);
    });
    action
}

fn show_body(ui: &mut egui::Ui, width: f32, view: &ReplayView) -> ReplayAction {
    let mut action = ReplayAction::default();
    egui::ScrollArea::vertical()
        .id_salt("body")
        .auto_shrink(false)
        .min_scrolled_height(0.0)
        .scroll_source(egui::containers::scroll_area::ScrollSource {
            // A drag on the timeline seeks. The wheel still reaches a note
            // that had to wrap in a short well.
            drag: egui::containers::scroll_area::DragScroll::Never,
            ..Default::default()
        })
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = width.min(ui.available_width()).max(0.0);
            ui.set_width(width);
            action = controls(ui, width, view);
            if let Some(note) = note(
                view.now,
                view.end,
                view.broken,
                view.jump,
                &view.version,
                view.rate,
            ) {
                ui.add_space(3.0);
                let ink = if view.broken.is_some() {
                    palette::DANGER
                } else {
                    palette::PARCHMENT
                };
                let line = ui.label(egui::RichText::new(&note.line).size(13.0).color(ink));
                if let Some(more) = note.more {
                    line.on_hover_text(more);
                }
            }
        });
    action
}

fn controls(ui: &mut egui::Ui, width: f32, view: &ReplayView) -> ReplayAction {
    let frame = layout(width);
    let (area, _) = ui.allocate_exact_size(vec2(width, frame.height), Sense::hover());
    let place = |local: Rect| local.translate(area.min.to_vec2());
    let alive = ui.is_enabled();
    let mut action = ReplayAction::default();

    paint_heading(ui, place(heading(width)), view);

    let playing = alive && can_toggle(view.now, view.end, view.broken, view.jump.is_some());
    let play = hit(ui, place(frame.play), "play", playing, false).on_hover_text(hold_tip(view));
    paint_plate(
        ui.painter(),
        place(frame.play),
        play.hovered(),
        play.is_pointer_button_down_on(),
        false,
        playing,
    );
    paint_transport(
        ui,
        place(frame.play),
        if view.paused { Mark::Play } else { Mark::Pause },
        if view.paused { "Play" } else { "Pause" },
        plate_ink(playing, false, play.hovered()),
    );
    if play.clicked() {
        action.pause = Some(!view.paused);
    }

    let again = alive && can_restart(view.jump.is_some());
    let restart = hit(ui, place(frame.restart), "restart", again, false)
        .on_hover_text("From the start of the match");
    paint_plate(
        ui.painter(),
        place(frame.restart),
        restart.hovered(),
        restart.is_pointer_button_down_on(),
        false,
        again,
    );
    paint_transport(
        ui,
        place(frame.restart),
        Mark::Restart,
        "Restart",
        plate_ink(again, false, restart.hovered()),
    );
    if restart.clicked() {
        action.restart = true;
    }

    for (index, word) in SPEED_WORDS.iter().enumerate() {
        let lit = index == view.speed;
        let rect = place(frame.speeds[index]);
        let response =
            hit(ui, rect, ("speed", index), alive, false).on_hover_text(SPEED_ABOUT[index]);
        paint_plate(
            ui.painter(),
            rect,
            response.hovered(),
            response.is_pointer_button_down_on(),
            lit,
            alive,
        );
        fit_text(
            ui.painter(),
            word,
            rect.shrink(2.0),
            plate_ink(alive, lit, response.hovered()),
        );
        if response.clicked() && !lit {
            action.speed = Some(index);
        }
    }

    action.seek = timeline(ui, place(frame.timeline), view);
    viewer(ui, place(frame.viewer), view, alive, &mut action);
    action
}

/// How far the controls sit in a well of `width`. Speeds share the row with
/// Play and Restart while each chip can stay readable, and drop under them
/// when the well is narrow.
fn layout(width: f32) -> Frame {
    let width = width.max(0.0);
    let stacked = stacks(width);
    let y = HEAD + GAP;
    let (play, restart, speeds) = if stacked {
        let (play, restart) = pair(width, y);
        let speeds = chips(0.0, width, y + BUTTON + GAP);
        (play, restart, speeds)
    } else {
        let play = Rect::from_min_size(pos2(0.0, y), vec2(MAIN, BUTTON));
        let restart = Rect::from_min_size(pos2(MAIN + GAP, y), vec2(MAIN, BUTTON));
        let x = MAIN * 2.0 + GAP * 2.0;
        let speeds = chips(x, (width - x).max(0.0), y);
        (play, restart, speeds)
    };
    let after = if stacked {
        y + BUTTON + GAP + BUTTON
    } else {
        y + BUTTON
    };
    let timeline = Rect::from_min_size(pos2(0.0, after + GAP), vec2(width, TIMELINE_H));
    let viewer = Rect::from_min_size(pos2(0.0, timeline.bottom() + GAP), vec2(width, VIEWER_H));
    Frame {
        play,
        restart,
        speeds,
        timeline,
        viewer,
        height: viewer.bottom(),
    }
}

fn stacks(width: f32) -> bool {
    let gaps = GAP * (SPEED_N as f32 + 1.0);
    width < MAIN * 2.0 + CHIP_MIN * SPEED_N as f32 + gaps
}

fn heading(width: f32) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(width.max(0.0), HEAD))
}

fn pair(width: f32, y: f32) -> (Rect, Rect) {
    let gap = if width <= 1.0 {
        0.0
    } else {
        GAP.min(width * 0.12)
    };
    let main = ((width - gap) * 0.5).clamp(0.0, MAIN);
    let second = (main + gap).min(width);
    let second_w = (width - second).clamp(0.0, main);
    (
        Rect::from_min_size(pos2(0.0, y), vec2(main.min(width), BUTTON)),
        Rect::from_min_size(pos2(second, y), vec2(second_w, BUTTON)),
    )
}

fn chips(x: f32, room: f32, y: f32) -> [Rect; SPEED_N] {
    let room = room.max(0.0);
    let mut gap = GAP;
    let mut chip = (room - gap * (SPEED_N - 1) as f32) / SPEED_N as f32;
    if chip < 0.0 {
        gap = 0.0;
        chip = room / SPEED_N as f32;
    }
    std::array::from_fn(|i| {
        Rect::from_min_size(pos2(x + (chip + gap) * i as f32, y), vec2(chip, BUTTON))
    })
}

fn paint_heading(ui: &egui::Ui, rect: Rect, view: &ReplayView) {
    let painter = ui.painter().with_clip_rect(rect);
    let time = format!(
        "{} / {}",
        clock(seconds(view.now, view.rate)),
        clock(seconds(view.end, view.rate))
    );
    let galley = painter.layout_no_wrap(time, FontId::monospace(13.0), IVORY);
    if rect.width() > galley.size().x + 80.0 {
        let title = theme::display_galley(ui, "Replay", 15.0, 1.5, palette::GOLD);
        painter.galley(
            pos2(rect.left(), rect.center().y - title.size().y * 0.5),
            title,
            palette::GOLD,
        );
    }
    painter.galley(
        pos2(
            rect.right() - galley.size().x,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        IVORY,
    );
}

fn paint_plate(
    painter: &egui::Painter,
    rect: Rect,
    hot: bool,
    pressed: bool,
    lit: bool,
    enabled: bool,
) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let (fill, edge) = if !enabled {
        (palette::BUTTON, palette::GOLD_DIM.gamma_multiply(0.45))
    } else if lit {
        (palette::CARD_SELECTED, palette::GOLD)
    } else if pressed || hot {
        (palette::BUTTON_HOVER, palette::GOLD)
    } else {
        (palette::PLAQUE, Color32::from_rgb(60, 79, 95))
    };
    painter.rect(
        rect,
        4.0,
        fill,
        Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
}

fn plate_ink(enabled: bool, lit: bool, hot: bool) -> Color32 {
    if !enabled {
        palette::PARCHMENT_DIM.gamma_multiply(0.7)
    } else if lit || hot {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    }
}

fn paint_transport(ui: &egui::Ui, rect: Rect, mark: Mark, word: &str, ink: Color32) {
    if rect.width() < 4.0 {
        return;
    }
    let words = rect.width() >= WORD_AT;
    let icon = if words {
        Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(16.0, 16.0))
    } else {
        Rect::from_center_size(rect.center(), vec2(16.0, 16.0))
    };
    paint_mark(ui.painter(), icon, mark, ink);
    if words {
        fit_text(
            ui.painter(),
            word,
            Rect::from_min_max(pos2(rect.left() + 28.0, rect.top()), rect.max).shrink(2.0),
            ink,
        );
    }
}

pub(super) fn paint_mark(painter: &egui::Painter, rect: Rect, mark: Mark, color: Color32) {
    match mark {
        Mark::Play => {
            let h = rect.height() * 0.36;
            let w = h * 0.9;
            let c = rect.center() + vec2(rect.width() * 0.08, 0.0);
            painter.add(Shape::convex_polygon(
                vec![c + vec2(-w, -h), c + vec2(w, 0.0), c + vec2(-w, h)],
                color,
                Stroke::NONE,
            ));
        }
        Mark::Pause => {
            let h = rect.height() * 0.62;
            let w = (rect.width() * 0.16).clamp(2.0, 3.2);
            for dx in [-1.0, 1.0] {
                painter.rect_filled(
                    Rect::from_center_size(rect.center() + vec2(dx * w * 1.35, 0.0), vec2(w, h)),
                    0.6,
                    color,
                );
            }
        }
        Mark::Restart => paint_restart(painter, rect, color),
    }
}

fn paint_restart(painter: &egui::Painter, rect: Rect, color: Color32) {
    let radius = rect.width().min(rect.height()) * 0.34;
    if radius < 2.0 {
        return;
    }
    let center = rect.center();
    let stroke = Stroke::new((radius * 0.22).clamp(1.15, 1.7), color);
    let points: Vec<Pos2> = (0..18)
        .map(|i| {
            let t = i as f32 / 17.0;
            let angle = -0.7 + t * 4.9;
            center + vec2(angle.cos(), angle.sin()) * radius
        })
        .collect();
    painter.add(Shape::line(points.clone(), stroke));
    let end = points[points.len() - 1];
    let prev = points[points.len() - 3];
    let dir = (end - prev).normalized();
    let side = vec2(-dir.y, dir.x) * (radius * 0.42);
    let back = dir * (radius * 0.5);
    painter.add(Shape::line(
        vec![end - back + side, end, end - back - side],
        stroke,
    ));
}

fn fit_text(painter: &egui::Painter, text: &str, rect: Rect, ink: Color32) {
    if rect.width() < 2.0 || rect.height() < 2.0 {
        return;
    }
    let painter = painter.with_clip_rect(rect);
    let mut size = 13.0;
    let galley = loop {
        let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(size), ink);
        if galley.size().x <= rect.width() || size <= 8.0 {
            break galley;
        }
        size -= 0.5;
    };
    painter.galley(rect.center() - galley.size() * 0.5, galley, ink);
}

/// The match from start to end. The tail past a break is dim: a click there
/// lands on the break, which is as far as this version can play.
fn timeline(ui: &mut egui::Ui, rect: Rect, view: &ReplayView) -> Option<u64> {
    let seekable = ui.is_enabled() && can_seek(view.end, view.broken);
    let response = hit(ui, rect, "timeline", seekable, true);
    let track = track_of(rect);
    let stop = stop_tick(view.end, view.broken);
    let painter = ui.painter().with_clip_rect(rect);
    if track.width() > 0.0 {
        painter.rect_filled(track, 3.0, Color32::from_black_alpha(150));
        painter.rect_filled(
            Rect::from_min_max(
                track.min,
                pos2(x_of(view.now, track, view.end), track.bottom()),
            ),
            3.0,
            palette::GOLD_DIM,
        );
        if let Some(broken) = view.broken {
            let x = x_of(broken, track, view.end);
            painter.rect_filled(
                Rect::from_min_max(pos2(x, track.top()), track.max),
                3.0,
                Color32::from_black_alpha(120),
            );
            painter.line_segment(
                [pos2(x, rect.top() + 3.0), pos2(x, rect.bottom() - 3.0)],
                Stroke::new(2.0, palette::DANGER),
            );
        }
        if let Some((_, target)) = view.jump {
            painter.circle_stroke(
                pos2(x_of(target, track, view.end), track.center().y),
                5.5,
                Stroke::new(1.5, palette::GOLD),
            );
        }
        painter.circle_filled(
            pos2(x_of(view.now, track, view.end), track.center().y),
            4.5,
            palette::GOLD_BRIGHT,
        );
    }

    if !seekable {
        if let Some(note) = note(
            view.now,
            view.end,
            view.broken,
            view.jump,
            &view.version,
            view.rate,
        ) {
            response.on_hover_text(note.line);
        }
        return None;
    }

    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let Some(pointer) = pointer else {
        return None;
    };
    let tick = tick_at(pointer.x, track, view.end, stop);
    if response.hovered() || response.dragged() {
        let x = x_of(tick, track, view.end);
        painter.line_segment(
            [pos2(x, rect.top() + 2.0), pos2(x, rect.bottom() - 2.0)],
            Stroke::new(1.0, palette::PARCHMENT),
        );
        response
            .clone()
            .on_hover_text(clock(seconds(tick, view.rate)));
    }
    (response.clicked() || response.drag_stopped()).then_some(tick)
}

fn viewer(
    ui: &mut egui::Ui,
    rect: Rect,
    view: &ReplayView,
    alive: bool,
    action: &mut ReplayAction,
) {
    if rect.width() < 8.0 || rect.height() < 8.0 {
        return;
    }
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    row.shrink_clip_rect(rect);
    if !alive {
        row.disable();
    }
    row.spacing_mut().item_spacing.x = 6.0;
    row.spacing_mut().button_padding = vec2(6.0, 1.0);
    row.spacing_mut().interact_size.y = (rect.height() - 4.0).max(16.0);
    row.horizontal(|ui| {
        if rect.width() >= 168.0 {
            ui.label(
                egui::RichText::new("Seen by")
                    .size(13.0)
                    .color(palette::PARCHMENT_DIM),
            );
        }
        let width = (ui.available_width() - 2.0).max(24.0);
        egui::ComboBox::from_id_salt("replay_view")
            .selected_text(eyes(view))
            .truncate()
            .width(width.min(rect.width()))
            .show_ui(ui, |ui| {
                if ui.selectable_label(view.whole_map, "Whole map").clicked() {
                    action.eyes = Some(None);
                }
                for (player, name) in &view.players {
                    let lit = !view.whole_map && *player == view.viewed;
                    if ui.selectable_label(lit, name).clicked() {
                        action.eyes = Some(Some(*player));
                    }
                }
            })
            .response
            .on_hover_text("The whole map, or the match as one player saw it");
    });
}

fn hit(
    ui: &mut egui::Ui,
    rect: Rect,
    id: impl std::hash::Hash + std::fmt::Debug,
    enabled: bool,
    drag: bool,
) -> egui::Response {
    let sense = if enabled && drag {
        Sense::click_and_drag()
    } else if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let response = ui.interact(rect, ui.id().with(id), sense);
    if enabled {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

fn hold_tip(view: &ReplayView) -> String {
    if let Some((_, target)) = view.jump {
        return format!("Going to {}…", clock(seconds(target, view.rate)));
    }
    if view.broken == Some(0) {
        return "This version can't play this replay.".to_owned();
    }
    if view.broken.is_some() {
        return "The replay has stopped.".to_owned();
    }
    if view.now >= view.end {
        return "The end of the match.".to_owned();
    }
    if view.paused {
        "Play the replay".to_owned()
    } else {
        "Hold the replay".to_owned()
    }
}

fn eyes(view: &ReplayView) -> String {
    if view.whole_map {
        return "Whole map".to_owned();
    }
    view.players
        .iter()
        .find(|(player, _)| *player == view.viewed)
        .map(|(_, name)| name.clone())
        .unwrap_or_else(|| "Whole map".to_owned())
}

/// "(you)" is the player whose history the replay was opened from, not
/// whoever the bar is currently watching as.
fn watched_name(kind: SeatKind, name: &str, empire: &str, you: bool) -> String {
    let name = match kind {
        SeatKind::Computer(_) => format!("{empire} (computer)"),
        _ if name.is_empty() => empire.to_owned(),
        _ => name.to_owned(),
    };
    if you {
        format!("{name} (you)")
    } else {
        name
    }
}

fn seconds(tick: u64, rate: u32) -> u32 {
    let rate = u64::from(rate.max(1));
    (tick / rate).min(u64::from(u32::MAX)) as u32
}

fn can_toggle(now: u64, end: u64, broken: Option<u64>, jumping: bool) -> bool {
    !jumping && broken.is_none() && now < end
}

fn can_restart(jumping: bool) -> bool {
    !jumping
}

/// A scrubber only where a click can move. Tick 0 of a replay this version
/// cannot play, and an empty recording, are not one.
fn can_seek(end: u64, broken: Option<u64>) -> bool {
    end > 0 && broken != Some(0)
}

fn stop_tick(end: u64, broken: Option<u64>) -> u64 {
    broken.unwrap_or(end).min(end)
}

fn track_of(timeline: Rect) -> Rect {
    let inset = (timeline.width() * 0.02).clamp(0.0, 4.0);
    let height = 6.0_f32.min(timeline.height() * 0.45).max(0.0);
    Rect::from_center_size(
        timeline.center(),
        vec2(
            (timeline.width() - inset * 2.0).clamp(0.0, timeline.width()),
            height,
        ),
    )
}

fn x_of(tick: u64, track: Rect, end: u64) -> f32 {
    let share = if end == 0 {
        0.0
    } else {
        (tick as f32 / end as f32).clamp(0.0, 1.0)
    };
    track.left() + track.width() * share
}

fn tick_at(x: f32, track: Rect, end: u64, stop: u64) -> u64 {
    if end == 0 || track.width() <= f32::EPSILON {
        return 0;
    }
    let along = ((x - track.left()) / track.width()).clamp(0.0, 1.0);
    let tick = (along * end as f32) as u64;
    tick.min(stop).min(end)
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
    rate: u32,
) -> Option<Note> {
    if let Some((_, target)) = jump {
        return Some(Note {
            line: format!("Going to {}…", clock(seconds(target, rate))),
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
            line: format!("The replay stops at {}.", clock(seconds(at, rate))),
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
    use crate::settings::Settings;
    use egui::{Event, Modifiers, PointerButton};

    use crate::ui::hud_bar::WELL_MARGIN as WELL;

    fn sample() -> ReplayView {
        ReplayView {
            now: 200,
            end: 1_000,
            rate: 20,
            paused: false,
            speed: 1,
            broken: None,
            jump: None,
            whole_map: true,
            version: "0.12.0".to_owned(),
            viewed: PlayerId::PLAYER_1,
            players: vec![
                (PlayerId::PLAYER_1, "Elizabeth (you)".to_owned()),
                (PlayerId::PLAYER_2, "France (computer)".to_owned()),
            ],
        }
    }

    fn rects(frame: &Frame) -> Vec<Rect> {
        let mut rects = vec![frame.play, frame.restart, frame.timeline, frame.viewer];
        rects.extend(frame.speeds);
        rects
    }

    fn separated(a: Rect, b: Rect) -> bool {
        a.right() <= b.left() + 0.05
            || b.right() <= a.left() + 0.05
            || a.bottom() <= b.top() + 0.05
            || b.bottom() <= a.top() + 0.05
    }

    fn screen() -> Rect {
        Rect::from_min_size(Pos2::ZERO, vec2(1440.0, 900.0))
    }

    fn section_for(screen: Rect, mode: HudLayout) -> Rect {
        super::super::bar_layout(
            screen,
            &Settings {
                hud_layout: mode,
                ..Settings::default()
            },
        )
        .commands
    }

    fn at(section: Rect, local: Rect) -> Pos2 {
        section.min + WELL + local.center().to_vec2()
    }

    fn drive(
        ctx: &egui::Context,
        screen: Rect,
        mode: HudLayout,
        view: &ReplayView,
        held: bool,
        events: Vec<Event>,
    ) -> ReplayAction {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        });
        let action = stage(ctx, section_for(screen, mode), mode, view, held);
        ctx.end_pass().drop_without_applying_deltas();
        action
    }

    fn click(mode: HudLayout, view: &ReplayView, held: bool, pos: Pos2) -> ReplayAction {
        let ctx = egui::Context::default();
        let screen = screen();
        let moved = vec![Event::PointerMoved(pos)];
        drive(&ctx, screen, mode, view, held, moved.clone());
        drive(&ctx, screen, mode, view, held, moved);
        drive(
            &ctx,
            screen,
            mode,
            view,
            held,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }],
        );
        drive(
            &ctx,
            screen,
            mode,
            view,
            held,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }],
        )
    }

    #[test]
    fn speed_words_follow_the_playback_rates() {
        assert_eq!(SPEED_WORDS.len(), crate::replay::SPEEDS.len());
        assert_eq!(SPEED_ABOUT.len(), crate::replay::SPEEDS.len());
    }

    #[test]
    fn wide_bar_puts_speeds_beside_play_and_a_narrow_one_stacks_them() {
        let wide = layout(360.0);
        assert!(wide.height <= 112.0, "{}", wide.height);
        assert!(wide.speeds[0].left() >= wide.restart.right() - 0.05);
        assert!((wide.speeds[0].top() - wide.play.top()).abs() < 0.05);
        assert!((wide.speeds[SPEED_N - 1].right() - 360.0).abs() < 0.05);
        assert!(wide.timeline.top() >= wide.play.bottom() - 0.05);
        assert!(wide.viewer.top() >= wide.timeline.bottom() - 0.05);
        assert!(separated(wide.play, wide.restart));

        let narrow = layout(200.0);
        assert!(narrow.speeds[0].top() >= narrow.play.bottom() - 0.05);
        assert!((narrow.speeds[SPEED_N - 1].right() - 200.0).abs() < 0.05);
        assert!(narrow.play.width() >= WORD_AT - 0.05);

        for width in [0.0, 16.0, 48.0, 160.0, 325.0, 326.0, 364.0, 520.0] {
            let frame = layout(width);
            for rect in rects(&frame) {
                assert!(
                    rect.left() >= -0.05 && rect.right() <= width + 0.05,
                    "{width} {rect:?}"
                );
                assert!(rect.height() >= 0.0 && rect.width() >= 0.0);
            }
            for (i, chip) in frame.speeds.iter().enumerate() {
                for other in &frame.speeds[i + 1..] {
                    assert!(separated(*chip, *other), "{chip:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn a_scrub_stays_inside_the_match_and_stops_at_a_break() {
        let timeline = layout(360.0).timeline;
        let track = track_of(timeline);
        assert_eq!(tick_at(track.left(), track, 1_000, 1_000), 0);
        assert_eq!(tick_at(track.center().x, track, 1_000, 1_000), 500);
        assert_eq!(tick_at(track.right(), track, 1_000, 1_000), 1_000);
        assert_eq!(tick_at(track.right() + 40.0, track, 1_000, 400), 400);
        assert_eq!(tick_at(track.left() - 20.0, track, 1_000, 1_000), 0);
        assert_eq!(tick_at(track.center().x, track, 0, 0), 0);
        assert!(can_seek(1_000, None));
        assert!(can_seek(1_000, Some(400)));
        assert!(!can_seek(1_000, Some(0)));
        assert!(!can_seek(0, None));
    }

    #[test]
    fn play_waits_for_match_left_and_restart_waits_out_a_jump() {
        assert!(can_toggle(10, 100, None, false));
        assert!(!can_toggle(100, 100, None, false));
        assert!(!can_toggle(10, 100, Some(50), false));
        assert!(!can_toggle(10, 100, None, true));
        assert!(!can_restart(true));
        assert!(can_restart(false));
    }

    #[test]
    fn names_mark_the_player_the_replay_was_opened_from() {
        assert_eq!(
            watched_name(SeatKind::Human, "", "England", true),
            "England (you)"
        );
        assert_eq!(
            watched_name(SeatKind::Other, "Ada", "England", false),
            "Ada"
        );
        assert_eq!(
            watched_name(
                SeatKind::Computer(shared::AiDifficulty::Hard),
                "",
                "France",
                false
            ),
            "France (computer)"
        );
        let mut view = sample();
        assert_eq!(eyes(&view), "Whole map");
        view.whole_map = false;
        assert_eq!(eyes(&view), "Elizabeth (you)");
        view.viewed = PlayerId::PLAYER_2;
        assert_eq!(eyes(&view), "France (computer)");
    }

    #[test]
    fn the_controls_say_why_a_replay_stopped() {
        assert_eq!(note(10, 100, None, None, "0.8.0", 20), None);
        let ended = note(100, 100, None, None, "0.8.0", 20).unwrap();
        assert_eq!(ended.line, "The end of the match.");
        let stopped = note(1_200, 4_000, Some(1_200), None, "0.8.0", 20).unwrap();
        assert_eq!(stopped.line, "The replay stops at 1:00.");
        assert!(stopped.more.unwrap().contains("version 0.8.0"));
        let never = note(0, 4_000, Some(0), None, "0.8.0", 20).unwrap();
        assert!(never.line.contains("can't play"), "{}", never.line);
        assert!(never.more.unwrap().contains("version 0.8.0"));
        let going = note(0, 4_000, None, Some((10, 2_400)), "0.8.0", 20).unwrap();
        assert_eq!(going.line, "Going to 2:00…");
    }

    #[test]
    fn pause_play_speed_restart_and_scrub_report_the_existing_actions() {
        let screen = screen();
        let section = section_for(screen, HudLayout::Crown);
        let frame = layout(section.width() - WELL.x * 2.0);
        let view = sample();

        let held = click(HudLayout::Crown, &view, false, at(section, frame.play));
        assert_eq!(held.pause, Some(true));
        assert!(!held.restart);
        assert!(held.seek.is_none());

        let faster = click(HudLayout::Crown, &view, false, at(section, frame.speeds[4]));
        assert_eq!(faster.speed, Some(4));

        let again = click(HudLayout::Crown, &view, false, at(section, frame.restart));
        assert!(again.restart);

        let classic = section_for(screen, HudLayout::Classic);
        let classic_frame = layout(classic.width() - WELL.x * 2.0);
        let other = click(
            HudLayout::Classic,
            &view,
            false,
            at(classic, classic_frame.play),
        );
        assert_eq!(other.pause, Some(true));

        let scrub = click(HudLayout::Crown, &view, false, at(section, frame.timeline));
        let track = track_of(frame.timeline);
        let expected = tick_at(track.center().x, track, view.end, view.end);
        let got = scrub.seek.expect("timeline click seeks");
        assert!(
            (got as i64 - expected as i64).abs() <= 40,
            "{got} vs {expected}"
        );
    }

    #[test]
    fn a_finished_held_or_unplayable_bar_does_not_pretend_to_move() {
        let screen = screen();
        let section = section_for(screen, HudLayout::Classic);
        let frame = layout(section.width() - WELL.x * 2.0);
        let mut view = sample();
        view.now = view.end;
        let finished = click(HudLayout::Classic, &view, false, at(section, frame.play));
        assert_eq!(finished.pause, None);
        assert!(finished.seek.is_none());
        assert!(!finished.restart);
        assert_eq!(hold_tip(&view), "The end of the match.");

        view.now = 200;
        let held = click(HudLayout::Classic, &view, true, at(section, frame.play));
        assert_eq!(held, ReplayAction::default());

        view.broken = Some(0);
        let dead = click(
            HudLayout::Classic,
            &view,
            false,
            at(section, frame.timeline),
        );
        assert_eq!(dead.seek, None);
        assert_eq!(dead.pause, None);
        assert!(!dead.restart);
        assert_eq!(hold_tip(&view), "This version can't play this replay.");

        view.broken = Some(400);
        view.now = 100;
        let tail = click(
            HudLayout::Classic,
            &view,
            false,
            at(
                section,
                Rect::from_center_size(
                    frame.timeline.right_center() - vec2(6.0, 0.0),
                    vec2(4.0, 4.0),
                ),
            ),
        );
        assert_eq!(tail.seek, Some(400));
    }

    #[test]
    fn the_bar_takes_the_pointer_in_both_layouts_and_keeps_a_drag() {
        for (w, h) in [(400.0, 360.0), (720.0, 480.0), (1440.0, 900.0)] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            for mode in [HudLayout::Crown, HudLayout::Classic] {
                let ctx = egui::Context::default();
                let section = section_for(screen, mode);
                let inside = at(section, layout(section.width() - WELL.x * 2.).timeline);
                let corner = section.min + vec2(3.0, 3.0);
                // Above the well, on the map. Beside it can be the minimap.
                let outside = pos2(section.center().x, section.top() - 16.0);
                let view = sample();
                for pos in [inside, corner] {
                    drive(
                        &ctx,
                        screen,
                        mode,
                        &view,
                        false,
                        vec![Event::PointerMoved(pos)],
                    );
                    drive(
                        &ctx,
                        screen,
                        mode,
                        &view,
                        false,
                        vec![Event::PointerMoved(pos)],
                    );
                    assert!(
                        super::super::pointer_over_ui(&ctx),
                        "{mode:?} {w}x{h} {pos:?}"
                    );
                }
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerMoved(outside)],
                );
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerMoved(outside)],
                );
                assert!(
                    !super::super::pointer_over_ui(&ctx),
                    "{mode:?} {w}x{h} outside"
                );

                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerMoved(inside)],
                );
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerButton {
                        pos: inside,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::NONE,
                    }],
                );
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerMoved(outside)],
                );
                assert!(
                    super::super::ui_wants_pointer(&ctx),
                    "{mode:?} drag left the well"
                );
                assert!(!super::super::pointer_over_ui(&ctx));
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerButton {
                        pos: outside,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::NONE,
                    }],
                );
                drive(
                    &ctx,
                    screen,
                    mode,
                    &view,
                    false,
                    vec![Event::PointerMoved(outside)],
                );
                assert!(!super::super::ui_wants_pointer(&ctx));
            }
        }
    }
}
