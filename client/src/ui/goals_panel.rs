//! The match's goals (`shared::goals`), in a panel under the limits strip:
//! each with what it pays, whether it is a race, and a checklist of what it
//! asks, ticked off as the player gets it, or who reached it. The limits
//! strip counts the goals reached and opens it; so does G.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{Align2, RichText};
use shared::{GoalDef, PlayerId, WorldSnapshot};

use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::{MatchRoster, SimSession};

/// The key that opens and closes the panel.
pub const GOALS_KEY: (KeyCode, &str) = (KeyCode::KeyG, "G");
/// The panel's width.
const WIDTH: f32 = 300.0;
/// Space between the limits strip and the panel.
const BELOW_STRIP: f32 = 6.0;

/// Whether the goals panel is open.
#[derive(Resource, Default)]
pub struct GoalsPanel {
    pub open: bool,
}

/// Where a goal stands for one player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalState {
    /// They have reached it.
    Reached,
    /// A race someone else won first: closed to them.
    WonBy(PlayerId),
    /// Still to reach.
    Open,
}

/// Where `goal` stands for `me` in `snapshot`.
pub fn goal_state(goal: &GoalDef, me: PlayerId, snapshot: &WorldSnapshot) -> GoalState {
    let reached = |player: &shared::PlayerSnapshot| player.goals.iter().any(|id| *id == goal.id);
    if snapshot.players.iter().any(|p| p.id == me && reached(p)) {
        return GoalState::Reached;
    }
    match snapshot.players.iter().find(|p| goal.race && reached(p)) {
        Some(winner) => GoalState::WonBy(winner.id),
        None => GoalState::Open,
    }
}

/// G opens and closes the panel, while nothing else has the keyboard.
pub fn toggle_goals_panel(
    keyboard: Res<ButtonInput<KeyCode>>,
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    mut panel: ResMut<GoalsPanel>,
) {
    if !keyboard.just_pressed(GOALS_KEY.0) {
        return;
    }
    let typing = contexts
        .ctx_mut()
        .is_ok_and(|ctx| ctx.egui_wants_keyboard_input());
    let any = session
        .info
        .as_ref()
        .is_some_and(|info| !info.goals().is_empty());
    if !typing && any {
        panel.open = !panel.open;
    }
}

/// Close the panel when a match ends.
pub fn close_goals_panel(mut panel: ResMut<GoalsPanel>) {
    panel.open = false;
}

pub fn ui_goals_panel(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    roster: Res<MatchRoster>,
    mut panel: ResMut<GoalsPanel>,
    mut pins: ResMut<super::Pins>,
) {
    if !panel.open {
        return;
    }
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    if info.goals().is_empty() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let me = selection.active_player;
    let holdings = info.holdings(me, snapshot);
    let top = ctx
        .data(|data| data.get_temp::<f32>(egui::Id::new(super::limits::PANEL_BOTTOM)))
        .unwrap_or(30.0);

    egui::Area::new(egui::Id::new("goals_panel"))
        .anchor(Align2::RIGHT_TOP, [-6.0, top + BELOW_STRIP])
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Goals")
                            .color(palette::GOLD_BRIGHT)
                            .size(15.0)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let close = ui.add(
                            egui::Label::new(
                                RichText::new("×").color(palette::PARCHMENT).size(16.0),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if close
                            .on_hover_text(format!("Close ({})", GOALS_KEY.1))
                            .clicked()
                        {
                            panel.open = false;
                        }
                    });
                });
                ui.add_space(2.0);
                // A scroll bar of its own room, never over the Pin labels.
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                egui::ScrollArea::vertical()
                    .max_height(ui.ctx().viewport_rect().height() * 0.6)
                    .show(ui, |ui| {
                        for goal in info.goals() {
                            ui.add_space(6.0);
                            let pin = super::Pin::Goal(goal.id.clone());
                            let pinned = pins.is_pinned(&pin);
                            let toggled = goal_row(
                                ui,
                                goal,
                                goal_state(goal, me, snapshot),
                                pinned,
                                || info.goal_checklist(goal, &holdings),
                                |player| roster.empire_name(player),
                            );
                            if toggled {
                                pins.toggle(pin);
                            }
                        }
                    });
            });
            super::limits::column_reaches(ui.ctx(), panel.response.rect.bottom());
        });
}

/// One goal: its name (and whether it is a race), what it pays, and where
/// it stands; one still open can be pinned. Whether its pin was clicked.
fn goal_row(
    ui: &mut egui::Ui,
    goal: &GoalDef,
    state: GoalState,
    pinned: bool,
    checklist: impl FnOnce() -> Vec<crate::session::Checked>,
    name: impl Fn(PlayerId) -> String,
) -> bool {
    let mut toggled = false;
    let closed = matches!(state, GoalState::WonBy(_));
    let heading = if closed {
        palette::PARCHMENT_DIM
    } else {
        palette::GOLD
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(&goal.name).color(heading).size(13.5).strong());
        if goal.race {
            ui.label(
                RichText::new("Race")
                    .color(palette::PARCHMENT_DIM)
                    .size(11.0),
            )
            .on_hover_text("Only the first to reach it is rewarded");
        }
        if state == GoalState::Open {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (text, colour, hover) = if pinned {
                    ("Pinned", palette::GOLD_BRIGHT, "Click to unpin it")
                } else {
                    (
                        "Pin",
                        palette::PARCHMENT_DIM,
                        "Keep its checklist on screen while the panel is closed",
                    )
                };
                let pin = ui.add(
                    egui::Label::new(RichText::new(text).color(colour).size(11.0))
                        .sense(egui::Sense::click()),
                );
                toggled = pin
                    .on_hover_text(hover)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked();
            });
        }
    });
    ui.label(
        RichText::new(format!("Reward: {}", goal.reward.describe()))
            .color(palette::PARCHMENT_DIM)
            .size(11.5),
    );
    match state {
        GoalState::Reached => {
            ui.label(RichText::new("✔ Reached").color(palette::BONUS).size(12.0));
        }
        GoalState::WonBy(player) => {
            let mut winner = name(player);
            if let Some(first) = winner.get(..1) {
                winner = first.to_uppercase() + &winner[1..];
            }
            ui.label(
                RichText::new(format!("{winner} reached it first"))
                    .color(palette::PARCHMENT_DIM)
                    .size(12.0),
            );
        }
        GoalState::Open => {
            for line in checklist() {
                let (mark, colour) = if line.met {
                    ("✔", palette::BONUS)
                } else {
                    ("•", palette::PARCHMENT)
                };
                ui.label(
                    RichText::new(format!("{mark} {}", line.text))
                        .color(colour)
                        .size(12.0),
                );
            }
        }
    }
    toggled
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{Requirement, Reward};

    fn snapshot(players: &[(u8, &[&str])]) -> WorldSnapshot {
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.players = players
            .iter()
            .map(|(id, goals)| shared::PlayerSnapshot {
                id: PlayerId(*id),
                resources: Default::default(),
                population: 0,
                population_cap: 0,
                current_age: shared::AgeId::new("ancient_age"),
                researched_techs: Vec::new(),
                storage: Default::default(),
                income: Default::default(),
                ordered: Vec::new(),
                status: shared::PlayerStatus::Playing,
                capital: None,
                land_share: 0,
                trade_roads: Vec::new(),
                ruler: None,
                rares: Vec::new(),
                looted: shared::ResourceBundle::ZERO,
                goals: goals.iter().map(|g| g.to_string()).collect(),
                resigned: false,
            })
            .collect();
        snapshot
    }

    fn goal(race: bool) -> GoalDef {
        GoalDef {
            id: "g".to_owned(),
            name: "G".to_owned(),
            requires: vec![Requirement::Cities { count: 3 }],
            reward: Reward::default(),
            race,
        }
    }

    #[test]
    fn a_goal_stands_reached_won_by_another_or_open() {
        let me = PlayerId(1);
        let mine = snapshot(&[(1, &["g"]), (2, &["g"])]);
        assert_eq!(goal_state(&goal(true), me, &mine), GoalState::Reached);
        let theirs = snapshot(&[(1, &[]), (2, &["g"])]);
        assert_eq!(
            goal_state(&goal(true), me, &theirs),
            GoalState::WonBy(PlayerId(2))
        );
        // Not a race: open to everyone still.
        assert_eq!(goal_state(&goal(false), me, &theirs), GoalState::Open);
        assert_eq!(
            goal_state(&goal(true), me, &snapshot(&[(1, &[])])),
            GoalState::Open
        );
    }
}
