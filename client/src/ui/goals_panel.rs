//! The match's goals (`shared::goals`), in a panel under the limits strip:
//! each with the reward it actually pays (resource glyphs, and a figure
//! when it pays units), whether it is a race, and a checklist of what it
//! asks. A requirement of several draws a bar from the real count; a
//! yes-or-no line does not. The limits strip counts the goals reached and
//! opens the panel; so does G (`Action::Goals`).

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{
    pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, WidgetInfo, WidgetType,
};
use shared::{GoalDef, Holdings, PlayerId, Requirement, ResourceBundle, Reward, WorldSnapshot};

use super::theme::{self, palette};
use super::{cost, limits};
use crate::input::SelectionState;
use crate::keys::Action;
use crate::session::{MatchRoster, SimSession};
use crate::settings::Settings;

/// The panel's width, inside the frame. The pin tracker has its own.
const WIDTH: f32 = 300.0;
/// In from the right edge, matching the tracker so the column lines up.
const RIGHT_MARGIN: f32 = 6.0;
/// The whole column, including the HUD frame's 12-point padding and 1-point stroke.
pub(super) const RIGHT_RESERVE: f32 = WIDTH + 2.0 * (12.0 + 1.0) + RIGHT_MARGIN;
/// Clear of the minimap and the lower panels, in both HUD layouts.
const ABOVE_HUD: f32 = 10.0;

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

/// One checklist line. `progress` is set only when the requirement asks for
/// more than one, so a bar is that fraction and not a decoration. `have`
/// never exceeds `need`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    pub text: String,
    pub met: bool,
    pub progress: Option<(u32, u32)>,
}

/// `requirements` as checklist lines, with a bar's numbers where a count
/// exists. The words are [`Requirement::describe`]; the "(4 of 6)" form
/// stays on the hover, since the bar already shows the fraction.
pub(super) fn steps(requirements: &[Requirement], holdings: &Holdings) -> Vec<Step> {
    requirements
        .iter()
        .map(|requirement| {
            let (have, need) = requirement.progress(holdings);
            Step {
                text: requirement.describe(),
                met: have >= need,
                progress: (need > 1).then_some((have, need)),
            }
        })
        .collect()
}

/// Units a reward actually pays, in the same words as [`Reward::describe`].
fn unit_label(reward: &Reward) -> String {
    let units: Vec<_> = reward
        .units
        .iter()
        .copied()
        .filter(|&(_, count)| count > 0)
        .collect();
    if units.is_empty() {
        return String::new();
    }
    Reward {
        resources: ResourceBundle::ZERO,
        units,
    }
    .describe()
}

/// Where the column sits this frame: under the limits strip (or whatever
/// is already stacked there) and short of the lower HUD in either layout.
pub(super) struct Shelf {
    /// Y offset from the screen top for a [`Align2::RIGHT_TOP`] anchor.
    pub anchor_y: f32,
    /// Room inside the frame before the plaque would meet the lower HUD.
    pub inner: f32,
}

impl Shelf {
    /// Let a short plaque grow when another pin arrives or the screen grows.
    /// Otherwise the area offers only its height from the previous frame.
    pub fn begin_list(&self, ui: &mut egui::Ui, width: f32) {
        ui.set_width(width);
        ui.set_max_height((self.inner - 2.0).max(0.0));
    }
}

/// Reserve a separate scrollbar gutter so Pin and Unpin remain clickable.
/// A short viewport may have less than egui's default minimum of 64 points.
pub(super) fn scroll_list(ui: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui)) {
    let mut style = egui::style::ScrollStyle::solid();
    style.handle_min_length = style.handle_min_length.min(ui.available_height());
    ui.spacing_mut().scroll = style;
    egui::ScrollArea::vertical()
        .min_scrolled_height(0.0)
        .show(ui, draw);
}

pub(super) fn shelf(ctx: &egui::Context, settings: &Settings) -> Shelf {
    let screen = ctx.content_rect();
    // `below_column` keeps the 8-point gap under the strip that hints and
    // the tutorial objective also use.
    let preferred = screen.top() + super::top_bar::height(ctx) + 8.0;
    let top = limits::below_column(ctx, preferred);
    let hud = super::bar_layout(screen, settings);
    let ceiling = hud.minimap.top().min(hud.panel_top()) - ABOVE_HUD;
    Shelf {
        anchor_y: top - screen.top(),
        inner: (ceiling - top - theme::hud_frame().total_margin().sum().y).max(0.0),
    }
}

/// Its key opens and closes the panel, while nothing else has the keyboard.
pub fn toggle_goals_panel(
    keyboard: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    mut panel: ResMut<GoalsPanel>,
) {
    if !settings.keys.just_pressed(Action::Goals, &keyboard) {
        return;
    }
    let typing = contexts
        .ctx_mut()
        .is_ok_and(|ctx| crate::ui::blocks_shortcuts(ctx));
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
    settings: Res<Settings>,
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
    let views: Vec<GoalView> = info
        .goals()
        .iter()
        .map(|goal| {
            let status = match goal_state(goal, me, snapshot) {
                GoalState::Reached => Status::Reached,
                GoalState::WonBy(player) => Status::WonBy(titled(roster.empire_name(player))),
                GoalState::Open => Status::Open,
            };
            GoalView {
                id: goal.id.clone(),
                name: goal.name.clone(),
                race: goal.race,
                reward: goal.reward.clone(),
                pinned: pins.is_pinned(&super::Pin::Goal(goal.id.clone())),
                steps: if matches!(status, Status::Open) {
                    steps(&goal.requires, &holdings)
                } else {
                    Vec::new()
                },
                status,
            }
        })
        .collect();
    let hit = show_goals(ctx, &views, &settings);
    if hit.closed {
        panel.open = false;
    }
    for id in hit.toggled {
        pins.toggle(super::Pin::Goal(id));
    }
}

enum Status {
    Open,
    Reached,
    WonBy(String),
}

struct GoalView {
    id: String,
    name: String,
    race: bool,
    reward: Reward,
    pinned: bool,
    steps: Vec<Step>,
    status: Status,
}

struct GoalsHit {
    panel: Rect,
    close: Rect,
    pins: Vec<(String, Rect)>,
    closed: bool,
    toggled: Vec<String>,
}

fn show_goals(ctx: &egui::Context, goals: &[GoalView], settings: &Settings) -> GoalsHit {
    let place = shelf(ctx, settings);
    let mut hit = GoalsHit {
        panel: Rect::NOTHING,
        close: Rect::NOTHING,
        pins: Vec::new(),
        closed: false,
        toggled: Vec::new(),
    };
    egui::Area::new(egui::Id::new("goals_panel"))
        .anchor(Align2::RIGHT_TOP, [-RIGHT_MARGIN, place.anchor_y])
        .show(ctx, |ui| {
            let panel = theme::hud_frame().show(ui, |ui| {
                place.begin_list(ui, WIDTH);
                ui.spacing_mut().item_spacing.y = 3.0;
                let close = format!("Close ({})", settings.keys.name(Action::Goals));
                let (closed, close) = heading(ui, "GOALS", &close);
                hit.closed = closed;
                hit.close = close;
                scroll_list(ui, |ui| {
                    for (index, goal) in goals.iter().enumerate() {
                        if index > 0 {
                            hairline(ui);
                        }
                        ui.push_id(&goal.id, |ui| {
                            if let Some((id, rect, on)) = goal_block(ui, goal) {
                                hit.pins.push((id, rect));
                                if on {
                                    hit.toggled.push(goal.id.clone());
                                }
                            }
                        });
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), panel.response.rect);
            limits::column_reaches(ui.ctx(), panel.response.rect.bottom());
            hit.panel = panel.response.rect;
        });
    hit
}

/// Small gold capitals, the objective card's kicker.
fn kicker(ui: &mut egui::Ui, text: &str, size: f32) -> egui::Response {
    let galley = theme::display_galley(ui, text, size, 1.2, palette::GOLD_BRIGHT);
    let (rect, response) = ui.allocate_exact_size(
        vec2(galley.size().x, galley.size().y.max(12.0)),
        Sense::hover(),
    );
    ui.painter().galley(
        pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        palette::GOLD_BRIGHT,
    );
    response
}

fn heading(ui: &mut egui::Ui, title: &str, close_hover: &str) -> (bool, Rect) {
    let mut closed = false;
    let mut close = Rect::NOTHING;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        kicker(ui, title, 11.0);
        let (rule, _) = ui.allocate_exact_size(vec2(32.0, 12.0), Sense::hover());
        ui.painter().hline(
            rule.x_range(),
            rule.center().y,
            Stroke::new(1.0, palette::GOLD.gamma_multiply(0.34)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let response = icon_button(ui, close_hover);
            closed = response.clicked();
            close = response.rect;
        });
    });
    (closed, close)
}

/// A square control with a drawn cross, large enough to hit. The word is
/// the hover and the accessible name, so the mark does not depend on a
/// font having a multiplication sign.
pub(super) fn icon_button(ui: &mut egui::Ui, hover: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(22.0, 18.0), Sense::click());
    let response = response
        .on_hover_text(hover)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, hover));
    let hot = response.hovered() || response.has_focus();
    let ink = if hot {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    ui.painter().rect(
        rect,
        2.0,
        if hot {
            palette::BUTTON_HOVER
        } else {
            palette::BUTTON
        },
        Stroke::new(
            1.0,
            if hot {
                palette::GOLD
            } else {
                palette::GOLD_DIM
            },
        ),
        egui::StrokeKind::Inside,
    );
    let center = rect.center();
    let stroke = Stroke::new(1.5, ink);
    ui.painter()
        .line_segment([center + vec2(-3.5, -3.5), center + vec2(3.5, 3.5)], stroke);
    ui.painter()
        .line_segment([center + vec2(3.5, -3.5), center + vec2(-3.5, 3.5)], stroke);
    response
}

fn chip(ui: &mut egui::Ui, label: &str, hover: &str, armed: bool) -> (Rect, bool) {
    let ink = if armed {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(11.5), ink);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 16.0, 18.0), Sense::click());
    let response = response
        .on_hover_text(hover)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let hot = response.hovered() || response.has_focus();
    ui.painter().rect(
        rect,
        2.0,
        if hot || armed {
            palette::BUTTON_HOVER
        } else {
            palette::BUTTON
        },
        Stroke::new(
            1.0,
            if hot || armed {
                palette::GOLD
            } else {
                palette::GOLD_DIM
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        rect.center() - galley.size() * 0.5,
        galley,
        if hot { palette::GOLD_BRIGHT } else { ink },
    );
    (rect, response.clicked())
}

/// Give a right-aligned title one row. An unbounded centered layout would
/// align the buttons halfway down the remaining scroll viewport.
pub(super) fn title_row(ui: &mut egui::Ui, draw: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        vec2(ui.available_width(), 20.0),
        egui::Layout::right_to_left(egui::Align::Center),
        draw,
    );
}

/// One goal. The pin chip's rect, when the goal can still be pinned.
fn goal_block(ui: &mut egui::Ui, goal: &GoalView) -> Option<(String, Rect, bool)> {
    let mut pin = None;
    title_row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        if matches!(goal.status, Status::Open) {
            let (label, hover) = if goal.pinned {
                ("Unpin", "Unpin it from the tracker")
            } else {
                (
                    "Pin",
                    "Keep its checklist on screen while the panel is closed",
                )
            };
            let (rect, clicked) = chip(ui, label, hover, goal.pinned);
            pin = Some((goal.id.clone(), rect, clicked));
        }
        if goal.race {
            kicker(ui, "RACE", 10.0).on_hover_text(
                "The first to reach it wins. Players who reach it in the same second all win.",
            );
        }
        let colour = match goal.status {
            Status::WonBy(_) => palette::PARCHMENT,
            Status::Open | Status::Reached => palette::GOLD_BRIGHT,
        };
        let width = (ui.available_width() - 4.0).max(24.0);
        let galley = theme::display_galley_within(ui, &goal.name, 15.0, 0.3, colour, width);
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, galley.size().y.max(16.0)), Sense::hover());
        ui.painter().galley(
            pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
            galley.clone(),
            colour,
        );
        if galley.elided {
            response.on_hover_text(&goal.name);
        }
    });
    reward_row(ui, &goal.reward);
    match &goal.status {
        Status::Reached => status_line(ui, "Reached", Mark::Done, palette::BONUS),
        Status::WonBy(name) => {
            status_line(
                ui,
                &format!("{name} reached it first"),
                Mark::Closed,
                palette::PARCHMENT,
            );
        }
        Status::Open => step_list(ui, &goal.steps),
    }
    pin
}

fn reward_row(ui: &mut egui::Ui, reward: &Reward) {
    let resources = cost::parts(&reward.resources);
    let units = unit_label(reward);
    if resources.is_empty() && units.is_empty() {
        return;
    }
    // `cost::line` draws an empty price as "Free". A goal that pays units
    // only is not free, so the glyphs are skipped unless one is actually paid.
    let response = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if !resources.is_empty() {
                cost::line(
                    ui,
                    &reward.resources,
                    12.5,
                    palette::PARCHMENT,
                    &ResourceBundle::ZERO,
                );
            }
            if !units.is_empty() {
                let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
                theme::paint_population_glyph(
                    ui.painter(),
                    rect.center() + vec2(0.0, 0.5),
                    palette::GOLD_BRIGHT,
                );
                ui.label(RichText::new(units).color(palette::PARCHMENT).size(12.5));
            }
        })
        .response;
    let words = reward.describe();
    if !words.is_empty() {
        response.on_hover_text(format!("Reward: {words}"));
    }
}

pub(super) fn step_list(ui: &mut egui::Ui, steps: &[Step]) {
    for step in steps {
        let colour = if step.met {
            palette::BONUS
        } else {
            palette::PARCHMENT
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            mark(ui, if step.met { Mark::Done } else { Mark::Todo });
            let label = ui.add(
                egui::Label::new(RichText::new(&step.text).color(colour).size(12.5))
                    .wrap_mode(egui::TextWrapMode::Wrap),
            );
            if let Some((have, need)) = step.progress.filter(|_| !step.met) {
                label.on_hover_text(format!("{} ({have} of {need})", step.text));
            }
        });
        if let Some((have, need)) = step.progress {
            progress_line(ui, have, need, step.met);
        }
    }
}

fn status_line(ui: &mut egui::Ui, text: &str, kind: Mark, colour: Color32) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        mark(ui, kind);
        ui.add(
            egui::Label::new(RichText::new(text).color(colour).size(12.5))
                .wrap_mode(egui::TextWrapMode::Wrap),
        );
    });
}

enum Mark {
    Done,
    Todo,
    Closed,
}

/// A tick once it is met, an empty gold box while it is still to do (not
/// red: nothing is refused, it is only unfinished), and a diamond when a
/// race has closed.
fn mark(ui: &mut egui::Ui, kind: Mark) {
    let (rect, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
    let painter = ui.painter();
    let box_rect = Rect::from_center_size(rect.center(), vec2(10.0, 10.0));
    match kind {
        Mark::Done => {
            let stroke = Stroke::new(1.6, palette::BONUS);
            let (left, low, right) = (
                pos2(box_rect.left() + 1.0, box_rect.center().y),
                pos2(box_rect.left() + 4.0, box_rect.bottom() - 1.0),
                box_rect.right_top() + vec2(-1.0, 1.0),
            );
            painter.line_segment([left, low], stroke);
            painter.line_segment([low, right], stroke);
        }
        Mark::Todo => {
            painter.rect_stroke(
                box_rect,
                1.0,
                Stroke::new(1.0, palette::GOLD),
                egui::StrokeKind::Inside,
            );
        }
        Mark::Closed => {
            theme::paint_diamond(painter, rect.center(), 4.0, palette::GOLD);
        }
    }
}

/// The tutorial step's bar: a dim gold track, a gold fill for the real
/// fraction, and the count in the same "current / needed" form.
fn progress_line(ui: &mut egui::Ui, have: u32, need: u32, met: bool) {
    let colour = if met {
        palette::BONUS
    } else {
        palette::GOLD_BRIGHT
    };
    let count = ui.painter().layout_no_wrap(
        format!("{have} / {need}"),
        FontId::proportional(11.0),
        colour,
    );
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 14.0), Sense::hover());
    let bar = Rect::from_min_max(
        pos2(rect.left(), rect.center().y - 1.5),
        pos2(
            (rect.right() - count.size().x - 8.0).max(rect.left() + 8.0),
            rect.center().y + 1.5,
        ),
    );
    ui.painter()
        .rect_filled(bar, 1.0, palette::GOLD.gamma_multiply(0.25));
    let fraction = if need == 0 {
        1.0
    } else {
        have as f32 / need as f32
    };
    let fill = Rect::from_min_max(
        bar.min,
        pos2(
            bar.left() + bar.width() * fraction.clamp(0.0, 1.0),
            bar.bottom(),
        ),
    );
    let ink = if met { palette::BONUS } else { palette::GOLD };
    if fill.width() > 0.0 {
        ui.painter().rect_filled(fill, 1.0, ink);
    }
    ui.painter().galley(
        pos2(
            rect.right() - count.size().x,
            rect.center().y - count.size().y * 0.5,
        ),
        count,
        colour,
    );
}

pub(super) fn hairline(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, palette::GOLD.gamma_multiply(0.34)),
    );
}

/// "the north" is shown "The north", as the panel always has.
fn titled(mut name: String) -> String {
    if let Some(first) = name.get(..1) {
        name = first.to_uppercase() + &name[1..];
    }
    name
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
                settled_share: 0,
                wins_at: None,
                classic: Default::default(),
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

    fn holdings(towns: u32) -> Holdings {
        let territory = shared::Territory::compute(4, &[]);
        let me = PlayerId(1);
        let towns = (0..towns).map(|index| {
            (
                shared::BuildingType::TownCenter,
                me,
                index as f32 * 3.0,
                0.0,
            )
        });
        Holdings::of(me, &territory, towns, [])
    }

    #[test]
    fn a_bar_exists_only_for_a_real_count() {
        let several = Requirement::Cities { count: 2 };
        let one = &steps(std::slice::from_ref(&several), &holdings(1))[0];
        assert_eq!(one.text, several.describe());
        assert_eq!(one.progress, Some((1, 2)));
        assert!(!one.met);
        let done = &steps(std::slice::from_ref(&several), &holdings(2))[0];
        assert_eq!(done.progress, Some((2, 2)));
        assert!(done.met);
        // Yes or no: a bar would invent a fraction the requirement hasn't.
        let single = Requirement::TradeRoads { count: 1 };
        let road = &steps(&[single], &Holdings::default())[0];
        assert!(road.progress.is_none());
        assert!(!road.met);
        assert_eq!(road.text, single.describe());
    }

    #[test]
    fn reward_icons_skip_what_is_not_paid() {
        let both = Reward {
            resources: ResourceBundle::new(150, 150, 0),
            units: vec![],
        };
        assert_eq!(
            cost::parts(&both.resources),
            [
                (shared::ResourceType::Food, 150),
                (shared::ResourceType::Wood, 150),
            ]
        );
        assert!(unit_label(&both).is_empty());
        // A zero count is not a unit reward, and an empty price is not "Free".
        let people = Reward {
            resources: ResourceBundle::ZERO,
            units: vec![(shared::UnitType::Citizen, 2), (shared::UnitType::Scout, 0)],
        };
        assert!(cost::parts(&people.resources).is_empty());
        assert_eq!(unit_label(&people), "2 citizens");
    }

    fn sample(id: &str, status: Status, pinned: bool) -> GoalView {
        GoalView {
            id: id.to_owned(),
            name: "Settlers".to_owned(),
            race: status_is_open(&status) && id.ends_with("race"),
            reward: Reward {
                resources: ResourceBundle::new(150, 150, 0),
                units: vec![],
            },
            pinned,
            steps: steps(&[Requirement::Cities { count: 2 }], &holdings(1)),
            status,
        }
    }

    fn status_is_open(status: &Status) -> bool {
        matches!(status, Status::Open)
    }

    fn pass(
        ctx: &egui::Context,
        size: egui::Vec2,
        settings: &Settings,
        events: Vec<egui::Event>,
        goals: &[GoalView],
    ) -> GoalsHit {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        });
        limits::start_column(ctx, super::super::top_bar::height(ctx));
        let hit = show_goals(ctx, goals, settings);
        ctx.end_pass().drop_without_applying_deltas();
        hit
    }

    fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    #[test]
    fn the_panel_clears_both_huds_and_pin_and_close_are_buttons() {
        let ctx = egui::Context::default();
        let goals = vec![
            sample("settlers", Status::Open, false),
            sample("three_cities_race", Status::Open, true),
            sample("growing", Status::Reached, false),
            sample("wonder", Status::WonBy("The north".to_owned()), false),
        ];
        for hud_layout in [
            crate::settings::HudLayout::Crown,
            crate::settings::HudLayout::Classic,
        ] {
            let settings = Settings {
                hud_layout,
                ..Default::default()
            };
            for size in [
                vec2(1366.0, 768.0),
                vec2(960.0, 600.0),
                vec2(800.0, 480.0),
                vec2(640.0, 360.0),
            ] {
                let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
                let hud = super::super::bar_layout(screen, &settings);
                pass(&ctx, size, &settings, vec![], &goals);
                let hit = pass(&ctx, size, &settings, vec![], &goals);
                let ceiling = hud.minimap.top().min(hud.panel_top()) - ABOVE_HUD;
                assert!(
                    hit.panel.bottom() <= ceiling + 0.5,
                    "{hud_layout:?} {size} bottom {} ceiling {ceiling}",
                    hit.panel.bottom()
                );
                assert!(hit.panel.top() + 0.5 >= super::super::top_bar::height(&ctx));
                assert!((size.x - hit.panel.right() - RIGHT_MARGIN).abs() < 1.5);
                assert!((size.x - hit.panel.left() - RIGHT_RESERVE).abs() < 1.5);
                let column = limits::below_column(&ctx, 0.0) - 8.0;
                assert!((column - hit.panel.bottom()).abs() < 1.0);
                assert_eq!(hit.pins.len(), 2, "closed goals are not pinnable");
                let first = hit.pins[0].1;
                assert!(first.top() - hit.close.bottom() < 12.0, "{first:?}");
                assert!(hit.panel.contains_rect(first), "{first:?} {:?}", hit.panel);
            }
        }
        let settings = Settings::default();
        let size = vec2(1280.0, 720.0);
        pass(&ctx, size, &settings, vec![], &goals);
        let hit = pass(&ctx, size, &settings, vec![], &goals);
        let close = hit.close.center();
        pass(
            &ctx,
            size,
            &settings,
            vec![egui::Event::PointerMoved(close)],
            &goals,
        );
        pass(&ctx, size, &settings, pointer(close, true), &goals);
        let hit = pass(&ctx, size, &settings, pointer(close, false), &goals);
        assert!(hit.closed);
        let pin = hit
            .pins
            .iter()
            .find(|(id, _)| id == "settlers")
            .map(|(_, rect)| rect.center())
            .unwrap();
        pass(
            &ctx,
            size,
            &settings,
            vec![egui::Event::PointerMoved(pin)],
            &goals,
        );
        pass(&ctx, size, &settings, pointer(pin, true), &goals);
        let hit = pass(&ctx, size, &settings, pointer(pin, false), &goals);
        assert_eq!(hit.toggled, vec!["settlers".to_owned()]);
        // One short goal stays a card, not a stretched column.
        pass(&ctx, vec2(1366.0, 768.0), &settings, vec![], &goals[..1]);
        let one = pass(&ctx, vec2(1366.0, 768.0), &settings, vec![], &goals[..1]);
        assert!(one.panel.height() < 200.0, "{}", one.panel.height());
    }
}
