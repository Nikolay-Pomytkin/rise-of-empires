//! The Crown strip. All four sections share one layout in egui points, so
//! changing UI scale reflows them just like resizing the window.
use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiTextureHandle};
use egui::{pos2, vec2, Color32, FontId, Mesh, Rect, Stroke};

use super::theme::palette;
use super::{fullscreen, goals_panel::GoalsPanel, leader_medallion, limits, resources};
use crate::game_state::{GameSetupData, GameState};
use crate::input::SelectionState;
use crate::render::ArtAssets;
use crate::session::SimSession;

const HEIGHT: f32 = 62.0;
const DROP: f32 = 18.0;
const COMPACT: f32 = 1000.0;
const ROW: f32 = 49.0;
pub(super) const MUTED: Color32 = Color32::from_rgb(192, 197, 193);
pub(super) const IVORY: Color32 = Color32::from_rgb(252, 242, 217);

#[derive(Debug)]
struct Layout {
    strip: Rect,
    resources: Rect,
    leader: Rect,
    limits: Rect,
    clock: Rect,
}

fn layout(width: f32, fullscreen: f32) -> Layout {
    let compact = width < COMPACT;
    let height = strip_height(width);
    let strip = Rect::from_min_size(egui::Pos2::ZERO, vec2(width, height));
    let end = (width - fullscreen).max(0.0);
    let (resources, leader, right) = if compact {
        // Two short rows keep even the sixth resource and the clock legible.
        // The browser's fullscreen control occupies the first row only.
        let split = (width - 395.0).clamp(60.0, 300.0).min(width);
        (
            Rect::from_min_max(strip.min, pos2(end, ROW)),
            Rect::from_min_max(pos2(0.0, ROW), pos2(split, height)),
            Rect::from_min_max(pos2(split, ROW), strip.max),
        )
    } else {
        let half = (width * 0.5 - 411.0).clamp(99.0, 161.0);
        let left = width * 0.5 - half;
        let right = width * 0.5 + half;
        (
            Rect::from_min_max(strip.min, pos2(left, height)),
            Rect::from_min_max(pos2(left, 0.0), pos2(right, height + DROP)),
            Rect::from_min_max(pos2(right, 0.0), pos2(end, height)),
        )
    };
    let clock_width = (right.width() * 0.24).clamp(84.0, 122.0).min(right.width());
    let mut clock = right;
    clock.min.x = right.right() - clock_width;
    let mut limits = right;
    limits.max.x = clock.left();
    Layout {
        strip,
        resources,
        leader,
        limits,
        clock,
    }
}

fn strip_height(width: f32) -> f32 {
    if width < COMPACT {
        2.0 * ROW
    } else {
        HEIGHT
    }
}

pub(super) fn height(ctx: &egui::Context) -> f32 {
    strip_height(ctx.viewport_rect().width())
}

/// Maximum depth of the strip, including the portrait. The camera lets the
/// north tip of the map scroll clear of this even when the UI is enlarged.
pub(crate) fn top_bar_depth(width: f32) -> f32 {
    strip_height(width) + if width < COMPACT { 0.0 } else { DROP }
}

/// Space for the notices below the portrait or the second row.
pub(super) fn below_center(ctx: &egui::Context) -> f32 {
    top_bar_depth(ctx.viewport_rect().width()) + 10.0
}

fn paint_strip(ui: &egui::Ui, rect: Rect) {
    let painter = ui.painter();
    let mut mesh = Mesh::default();
    let top = Color32::from_rgb(27, 43, 59);
    let base = Color32::from_rgb(14, 26, 40);
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), base);
    mesh.colored_vertex(rect.left_bottom(), base);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
    if rect.width() < COMPACT {
        painter.hline(rect.x_range(), ROW, Stroke::new(1.0_f32, palette::GOLD_DIM));
    }
    painter.hline(
        rect.x_range(),
        rect.bottom() - 4.0,
        Stroke::new(1.0_f32, palette::GOLD_DIM.gamma_multiply(0.55)),
    );
    painter.hline(
        rect.x_range(),
        rect.bottom() - 1.0,
        Stroke::new(1.5_f32, palette::GOLD),
    );
}

pub(super) fn separator(ui: &egui::Ui, rect: Rect) {
    ui.painter().vline(
        rect.left(),
        rect.shrink(13.0).y_range(),
        Stroke::new(1.0_f32, palette::GOLD.gamma_multiply(0.3)),
    );
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ui_top_bar(
    mut contexts: EguiContexts,
    setup: Res<GameSetupData>,
    empires: Res<sim::EmpireData>,
    art: Option<Res<ArtAssets>>,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut goals: ResMut<GoalsPanel>,
    state: Res<State<GameState>>,
    mut next: ResMut<NextState<GameState>>,
) {
    let chosen = setup
        .player_setup
        .as_ref()
        .and_then(|p| empires.get_leader(&p.leader));
    let texture = chosen
        .and_then(|(_, leader)| art.as_ref()?.leader_portrait(&leader.id))
        .map(|image| contexts.add_image(EguiTextureHandle::Strong(image)));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let active = session.current.as_ref().and_then(|snapshot| {
        let player = snapshot
            .players
            .iter()
            .find(|p| p.id == selection.active_player)?;
        Some((snapshot, player))
    });
    let age = active.and_then(|(_, player)| {
        let tree = session.info.as_ref()?.tech_tree();
        Some(tree.get_age(&player.current_age.0)?.name.as_str())
    });
    let empire = setup
        .player_setup
        .as_ref()
        .and_then(|p| empires.get_empire(&p.empire));
    let seconds = session.tick() / u64::from(session.tick_rate.max(1));
    let paused = *state.get() == GameState::Paused;
    let bar = layout(ctx.viewport_rect().width(), fullscreen::corner_room());
    limits::start_column(ctx, bar.strip.bottom());
    egui::Area::new(egui::Id::new("crown_bar"))
        .fixed_pos(egui::Pos2::ZERO)
        .constrain(false)
        .show(ctx, |ui| {
            ui.allocate_exact_size(bar.strip.size(), egui::Sense::hover());
            if paused {
                ui.disable();
            }
            paint_strip(ui, bar.strip);
            if let Some((snapshot, player)) = active {
                resources::show(ui, bar.resources, &session, player);
                limits::show(ui, bar.limits, &session, snapshot, player, &mut goals);
            }
            leader_medallion::show(
                ui,
                bar.leader,
                chosen,
                empire.map(|e| e.name.as_str()),
                age,
                texture,
            );
            if pause_clock(ui, bar.clock, seconds, paused) {
                next.set(GameState::Paused);
            }
        });
}

fn pause_clock(ui: &egui::Ui, rect: Rect, seconds: u64, paused: bool) -> bool {
    separator(ui, rect);
    let response = ui
        .interact(rect, ui.id().with("pause"), egui::Sense::click())
        .on_hover_text(if paused { "Paused" } else { "Pause (Esc)" });
    let painter = ui.painter().with_clip_rect(rect);
    if response.hovered() && !paused {
        painter.rect_filled(rect.shrink(6.0), 4.0, palette::BUTTON_HOVER);
    }
    let label = clock_label(seconds);
    let size = if rect.width() < 100.0 { 13.0 } else { 16.0 };
    let time = painter.layout_no_wrap(label, FontId::monospace(size), IVORY);
    let center = rect.center() - vec2(0.0, 1.0);
    let left = center.x - (time.size().x + 22.0) * 0.5;
    for dx in [2.0, 9.0] {
        let bar = Rect::from_center_size(pos2(left + dx, center.y), vec2(3.5, 13.0));
        painter.rect_filled(bar, 0.7, palette::GOLD_BRIGHT);
    }
    painter.galley(
        pos2(left + 22.0, center.y - time.size().y * 0.5),
        time,
        IVORY,
    );
    response.clicked() && !paused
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

pub(super) enum CountStyle {
    Inline(f32),
    Stacked,
}

/// A large current value and a smaller cap. Keep exact figures by moving
/// the cap underneath on narrow cells or when the pair is unusually long.
pub(super) fn count(
    ui: &egui::Ui,
    bounds: Rect,
    value: usize,
    limit: Option<usize>,
    style: CountStyle,
    colour: Color32,
) {
    let painter = ui.painter().with_clip_rect(bounds);
    let amount = value.to_string();
    let cap = limit.map(|n| format!("/{n}")).unwrap_or_default();
    let stack = matches!(style, CountStyle::Stacked);
    let size = match style {
        CountStyle::Inline(size) => size,
        CountStyle::Stacked => 14.0,
    };
    for font in [size, 14.0, 12.0] {
        let amount = painter.layout_no_wrap(amount.clone(), FontId::proportional(font), colour);
        let cap = painter.layout_no_wrap(
            cap.clone(),
            FontId::proportional((font * 0.68).max(11.0)),
            MUTED,
        );
        let width = amount.size().x + cap.size().x + 2.0;
        let stacked = stack || width > bounds.width();
        if stacked && font > 12.0 && (!stack || amount.size().x.max(cap.size().x) > bounds.width())
        {
            continue;
        }
        let x = bounds.left();
        let mid = bounds.center().y;
        let offset = if stacked {
            vec2(0.0, 6.5)
        } else {
            vec2(amount.size().x + 2.0, (font - 12.0) * 0.3)
        };
        painter.galley(
            pos2(
                x,
                mid - amount.size().y * 0.5 - if stacked { 6.0 } else { 0.0 },
            ),
            amount,
            colour,
        );
        painter.galley(pos2(x, mid - cap.size().y * 0.5) + offset, cap, MUTED);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_reads_minutes_and_seconds() {
        assert_eq!(clock_label(0), "00:00");
        assert_eq!(clock_label(485), "08:05");
        assert_eq!(clock_label(3729), "1:02:09");
    }

    #[test]
    fn sections_fit_at_both_scales_with_room_for_fullscreen() {
        for width in [400., 683., 853., 999., 1000., 1024., 1280., 1600., 2560.] {
            for reserved in [0., 34.] {
                let parts = layout(width, reserved);
                let cells = [parts.resources, parts.leader, parts.limits, parts.clock];
                for (i, rect) in cells.iter().enumerate() {
                    assert!(rect.is_positive() && rect.left() >= 0.0 && rect.right() <= width);
                    assert!(rect.bottom() <= top_bar_depth(width));
                    if rect.top() < 42.0 {
                        assert!(rect.right() <= width - reserved);
                    }
                    for other in &cells[..i] {
                        assert!(!rect.intersect(*other).is_positive(), "{parts:?}");
                    }
                }
                if width >= COMPACT {
                    assert_eq!(parts.leader.center().x, width / 2.);
                } else {
                    assert_eq!(parts.resources.bottom(), parts.clock.top());
                }
                assert_eq!(parts.leader.bottom(), top_bar_depth(width));
            }
        }
    }

    #[test]
    fn goals_and_pause_are_separate_click_targets_in_both_layouts() {
        use crate::session::MatchInfo;
        use shared::{PlayerId, WorldSnapshot};
        let session = SimSession {
            info: Some(MatchInfo::new(1, &default(), default())),
            ..default()
        };
        let mut world = WorldSnapshot::new(1);
        world.players.push(crate::dev_capture::scene_player(
            PlayerId::PLAYER_1,
            "modern_age",
        ));
        for width in [683., 1280.] {
            let ctx = egui::Context::default();
            let mut goals = GoalsPanel::default();
            let mut paused = false;
            let bar = layout(width, 34.);
            let mut click = |pos: egui::Pos2| {
                let button = |pressed| egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers: egui::Modifiers::NONE,
                };
                for event in [
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerMoved(pos),
                    button(true),
                    button(false),
                ] {
                    ctx.begin_pass(egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(width, 600.))),
                        events: vec![event],
                        ..default()
                    });
                    egui::Area::new(egui::Id::new("test_bar"))
                        .fixed_pos(egui::Pos2::ZERO)
                        .show(&ctx, |ui| {
                            ui.allocate_exact_size(bar.strip.size(), egui::Sense::hover());
                            limits::show(
                                ui,
                                bar.limits,
                                &session,
                                &world,
                                &world.players[0],
                                &mut goals,
                            );
                            paused |= pause_clock(ui, bar.clock, 3729, false);
                        });
                    ctx.end_pass().drop_without_applying_deltas();
                }
                (goals.open, paused)
            };
            let flag = bar.limits.right_center() - vec2(35., 0.);
            assert_eq!(click(flag), (true, false));
            assert_eq!(click(flag), (false, false));
            assert_eq!(click(bar.clock.center()), (false, true));
        }
    }
}
