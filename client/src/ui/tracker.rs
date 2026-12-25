//! Pinned goals and buildings: up to [`MOST_PINS`] things the player is
//! working toward, each with its checklist, kept on screen under the
//! limits strip. A count draws the same bar as the goals panel; a
//! yes-or-no line does not. Unpin is a button on the row. A building's
//! requirements are pinned by a right click on its tile on the build menu;
//! a goal from the goals panel. A pin goes by itself once it is met (a
//! building with nothing left to ask, with a notice; a goal reached, or a
//! race someone else won, which the news tells already) or can't be any
//! more (a wonder someone has finished, or the player is building
//! already). Presentation only: pins are kept in a saved match
//! (`SavedView::pins`) and forgotten when a new one starts or the match
//! is left.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Align2, Rect, Sense};
use serde::{Deserialize, Serialize};
use shared::{BuildingType, EntityType, Holdings, PlayerId, Requirement, WorldSnapshot};

use super::goals_panel::{self, goal_state, GoalState, GoalsPanel};
use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::{MatchInfo, SimSession};
use crate::settings::Settings;

/// The most things pinned at once. Pinning another lets the oldest go.
pub const MOST_PINS: usize = 3;
/// The tracker's width.
pub(super) const WIDTH: f32 = 240.0;
/// One thing pinned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pin {
    /// What a building requires.
    Building(BuildingType),
    /// A goal, by id.
    Goal(String),
}

/// What the player has pinned, oldest first.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct Pins {
    pins: Vec<Pin>,
}

impl Pins {
    pub fn all(&self) -> &[Pin] {
        &self.pins
    }

    pub fn is_pinned(&self, pin: &Pin) -> bool {
        self.pins.contains(pin)
    }

    /// Pin `pin`, or unpin it if it is pinned. Past [`MOST_PINS`], the
    /// oldest goes.
    pub fn toggle(&mut self, pin: Pin) {
        if let Some(at) = self.pins.iter().position(|p| *p == pin) {
            self.pins.remove(at);
            return;
        }
        self.pins.push(pin);
        let extra = self.pins.len().saturating_sub(MOST_PINS);
        self.pins.drain(..extra);
    }

    /// The pins a saved match had (at most [`MOST_PINS`]).
    pub fn resume(&mut self, pins: &[Pin]) {
        self.pins = pins.iter().take(MOST_PINS).cloned().collect();
    }

    pub fn clear(&mut self) {
        self.pins.clear();
    }
}

/// Where a pin stands. Settling a pin needs no formatted checklist.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Standing<'a> {
    /// Still being worked toward: its title and requirements.
    Open(&'a str, &'a [Requirement]),
    /// Everything it asks is there: a building ready to lay. Its name.
    Met(&'a str),
    /// Nothing left to track: a goal reached or closed, or something this
    /// match doesn't have (no requirements, no goals).
    Gone,
}

/// Each pass shares one count of the player's holdings across all pins.
fn standing<'a>(
    pin: &Pin,
    info: &'a MatchInfo,
    me: PlayerId,
    snapshot: &WorldSnapshot,
    holdings: &Holdings,
) -> Standing<'a> {
    match pin {
        Pin::Building(building) => {
            let Some(def) = info.building_def(*building) else {
                return Standing::Gone;
            };
            if !info.setup().requirements || def.requires.is_empty() {
                return Standing::Gone;
            }
            // A wonder that is no longer theirs to lay: its requirements,
            // met later, would be told as news of something they can't build.
            if def.is_wonder() && wonder_taken(*building, me, snapshot) {
                return Standing::Gone;
            }
            if def
                .requires
                .iter()
                .all(|requirement| requirement.met(holdings))
            {
                Standing::Met(&def.name)
            } else {
                Standing::Open(&def.name, &def.requires)
            }
        }
        Pin::Goal(id) => {
            let Some(goal) = info.goal(id) else {
                return Standing::Gone;
            };
            match goal_state(goal, me, snapshot) {
                GoalState::Open => Standing::Open(&goal.name, &goal.requires),
                _ => Standing::Gone,
            }
        }
    }
}

/// Whether wonder `kind` is no longer `me`'s to lay: someone has finished
/// it, or they have a foundation of it already (as the build menu's tile
/// and the placement ghost tell it, by [`shared::wonder_problem`]).
fn wonder_taken(kind: BuildingType, me: PlayerId, snapshot: &WorldSnapshot) -> bool {
    let buildings = snapshot
        .entities
        .iter()
        .filter_map(|e| match e.entity_type {
            EntityType::Building(other) => Some((other, e.owner, e.construction.is_none())),
            _ => None,
        });
    shared::wonder_problem(kind, me, buildings).is_some()
}

/// Unpin whatever is met or gone, with a notice for a building whose
/// requirements are all met.
pub fn settle_pins(
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    mut pins: ResMut<Pins>,
    mut news: ResMut<super::BattleNews>,
) {
    if pins.pins.is_empty() {
        return;
    }
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let me = selection.active_player;
    let holdings = info.holdings(me, snapshot);
    pins.pins
        .retain(|pin| match standing(pin, info, me, snapshot, &holdings) {
            Standing::Open(..) => true,
            Standing::Met(name) => {
                news.tell(
                    format!("You have everything the {name} requires."),
                    palette::BONUS,
                );
                false
            }
            Standing::Gone => false,
        });
}

/// Forget the pins when the match is left.
pub fn clear_pins(mut pins: ResMut<Pins>) {
    pins.clear();
}

/// The pins, under the limits strip (where the goals panel goes when it is
/// open, so then they wait).
pub fn ui_tracker(
    mut contexts: EguiContexts,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    settings: Res<Settings>,
    panel: Res<GoalsPanel>,
    mut pins: ResMut<Pins>,
) {
    if pins.pins.is_empty() || panel.open {
        return;
    }
    let (Some(snapshot), Some(info)) = (session.current.as_ref(), session.info.as_ref()) else {
        return;
    };
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let me = selection.active_player;
    let holdings = info.holdings(me, snapshot);
    let views: Vec<PinView> = pins
        .pins
        .iter()
        .filter_map(|pin| {
            let Standing::Open(title, requirements) = standing(pin, info, me, snapshot, &holdings)
            else {
                return None;
            };
            Some(PinView {
                pin: pin.clone(),
                title: title.to_owned(),
                steps: goals_panel::steps(requirements, &holdings),
            })
        })
        .collect();
    // A pin that is already met or gone leaves no empty plaque behind.
    if views.is_empty() {
        return;
    }
    if let Some(pin) = show_pins(ctx, &views, &settings).removed {
        pins.toggle(pin);
    }
}

struct PinView {
    pin: Pin,
    title: String,
    steps: Vec<goals_panel::Step>,
}

struct PinsHit {
    removed: Option<Pin>,
    panel: Rect,
    unpins: Vec<Rect>,
}

/// Which pin was unpinned, if the cross was clicked.
fn show_pins(ctx: &egui::Context, pins: &[PinView], settings: &Settings) -> PinsHit {
    let place = goals_panel::shelf(ctx, settings);
    let mut hit = PinsHit {
        removed: None,
        panel: Rect::NOTHING,
        unpins: Vec::new(),
    };
    egui::Area::new(egui::Id::new("pin_tracker"))
        .anchor(Align2::RIGHT_TOP, [-6.0, place.anchor_y])
        .show(ctx, |ui| {
            let tracker = theme::hud_frame().show(ui, |ui| {
                place.begin_list(ui, WIDTH);
                ui.spacing_mut().item_spacing.y = 2.0;
                goals_panel::scroll_list(ui, |ui| {
                    for (index, pin) in pins.iter().enumerate() {
                        if index > 0 {
                            goals_panel::hairline(ui);
                        }
                        ui.push_id(index, |ui| {
                            let (clicked, rect) = pin_block(ui, pin);
                            hit.unpins.push(rect);
                            if clicked {
                                hit.removed = Some(pin.pin.clone());
                            }
                        });
                    }
                });
            });
            theme::paint_hud_ornaments(ui.painter(), tracker.response.rect);
            super::limits::column_reaches(ui.ctx(), tracker.response.rect.bottom());
            hit.panel = tracker.response.rect;
        });
    hit
}

/// The objective's diamond, the name, and an unpin button that names itself.
fn pin_block(ui: &mut egui::Ui, pin: &PinView) -> (bool, Rect) {
    let mut unpin = false;
    let mut button = Rect::NOTHING;
    goals_panel::title_row(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let response = goals_panel::icon_button(ui, "Unpin");
        button = response.rect;
        if response.clicked() {
            unpin = true;
        }
        // Fill the row so the diamond sits on the left, opposite Unpin.
        let width = (ui.available_width() - 4.0).max(24.0);
        let text_width = (width - 16.0).max(16.0);
        let galley = theme::display_galley_within(
            ui,
            &pin.title,
            14.0,
            0.3,
            palette::GOLD_BRIGHT,
            text_width,
        );
        let (rect, response) =
            ui.allocate_exact_size(vec2(width, galley.size().y.max(16.0)), Sense::hover());
        theme::paint_diamond(
            ui.painter(),
            pos2(rect.left() + 5.0, rect.center().y),
            3.2,
            palette::GOLD_BRIGHT,
        );
        ui.painter().galley(
            pos2(rect.left() + 16.0, rect.center().y - galley.size().y * 0.5),
            galley.clone(),
            palette::GOLD_BRIGHT,
        );
        if galley.elided {
            response.on_hover_text(&pin.title);
        }
    });
    goals_panel::step_list(ui, &pin.steps);
    (unpin, button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinning_toggles_and_keeps_the_newest_three() {
        let mut pins = Pins::default();
        pins.toggle(Pin::Goal("a".to_owned()));
        pins.toggle(Pin::Building(BuildingType::HagiaSophia));
        pins.toggle(Pin::Goal("b".to_owned()));
        assert_eq!(pins.all().len(), 3);
        // A fourth lets the oldest go.
        pins.toggle(Pin::Goal("c".to_owned()));
        assert_eq!(
            pins.all(),
            &[
                Pin::Building(BuildingType::HagiaSophia),
                Pin::Goal("b".to_owned()),
                Pin::Goal("c".to_owned()),
            ]
        );
        // Pinned again, it is unpinned.
        pins.toggle(Pin::Goal("b".to_owned()));
        assert!(!pins.is_pinned(&Pin::Goal("b".to_owned())));
        let mut resumed = Pins::default();
        resumed.resume(&[
            Pin::Goal("a".to_owned()),
            Pin::Goal("b".to_owned()),
            Pin::Goal("c".to_owned()),
            Pin::Goal("d".to_owned()),
        ]);
        assert_eq!(resumed.all().len(), MOST_PINS);
    }

    #[test]
    fn a_pin_stands_open_met_or_gone() {
        let setup = shared::SkirmishSetup::default();
        let info = MatchInfo::new(7, &setup, Default::default());
        let me = PlayerId(1);
        let snapshot = WorldSnapshot::new(0);
        let holdings = info.holdings(me, &snapshot);
        // The Hagia Sophia asks for temples in two cities: open.
        let sophia = Pin::Building(BuildingType::HagiaSophia);
        assert!(matches!(
            standing(&sophia, &info, me, &snapshot, &holdings),
            Standing::Open(_, lines) if !lines.is_empty()
        ));
        // A farm asks for nothing: nothing to track.
        assert_eq!(
            standing(
                &Pin::Building(BuildingType::Farm),
                &info,
                me,
                &snapshot,
                &holdings
            ),
            Standing::Gone
        );
        // A goal the match has, and one it hasn't.
        assert!(matches!(
            standing(
                &Pin::Goal("settlers".to_owned()),
                &info,
                me,
                &snapshot,
                &holdings
            ),
            Standing::Open(..)
        ));
        assert_eq!(
            standing(
                &Pin::Goal("no_such_goal".to_owned()),
                &info,
                me,
                &snapshot,
                &holdings
            ),
            Standing::Gone
        );
        // Without goals or requirements, even pins from a save must go.
        let none = shared::SkirmishSetup {
            goals: false,
            requirements: false,
            ..setup
        };
        let info = MatchInfo::new(7, &none, Default::default());
        assert_eq!(
            standing(
                &Pin::Goal("settlers".to_owned()),
                &info,
                me,
                &snapshot,
                &holdings
            ),
            Standing::Gone
        );
        assert_eq!(
            standing(&sophia, &info, me, &snapshot, &holdings),
            Standing::Gone
        );
    }

    fn building(
        id: u64,
        kind: BuildingType,
        owner: PlayerId,
        construction: Option<f32>,
    ) -> shared::EntitySnapshot {
        shared::EntitySnapshot {
            id: shared::EntityId::new(id),
            entity_type: EntityType::Building(kind),
            position: [0.0; 3],
            owner: Some(owner),
            health: Some((100, 100)),
            selected_by: Vec::new(),
            citizen: None,
            production_queue: None,
            construction,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }
    }

    /// A wonder that can't be laid any more has nothing left to track: left
    /// pinned, it would be told as ready once its requirements were met.
    #[test]
    fn a_wonder_taken_is_gone() {
        let setup = shared::SkirmishSetup::default();
        let info = MatchInfo::new(7, &setup, Default::default());
        let (me, rival) = (PlayerId(1), PlayerId(2));
        let sophia = Pin::Building(BuildingType::HagiaSophia);
        let check = |snapshot: &WorldSnapshot| {
            standing(&sophia, &info, me, snapshot, &info.holdings(me, snapshot))
        };
        let with = |entity: shared::EntitySnapshot| {
            let mut snapshot = WorldSnapshot::new(0);
            snapshot.entities.push(entity);
            snapshot
        };

        // A rival's foundation leaves the race open.
        let racing = with(building(9, BuildingType::HagiaSophia, rival, Some(0.5)));
        assert!(matches!(check(&racing), Standing::Open(..)));
        // Finished by a rival, or by the player.
        for owner in [rival, me] {
            let built = with(building(9, BuildingType::HagiaSophia, owner, None));
            assert_eq!(check(&built), Standing::Gone);
        }
        // The player's own foundation: one is all they may have.
        let laid = with(building(9, BuildingType::HagiaSophia, me, Some(0.1)));
        assert_eq!(check(&laid), Standing::Gone);
        // Another wonder built changes nothing for this one.
        let other = with(building(9, BuildingType::GreatPyramid, rival, None));
        assert!(matches!(check(&other), Standing::Open(..)));
    }

    #[test]
    fn counted_requirements_keep_a_real_fraction_and_a_yes_or_no_does_not() {
        let setup = shared::SkirmishSetup::default();
        let info = MatchInfo::new(7, &setup, Default::default());
        let me = PlayerId(1);
        let snapshot = WorldSnapshot::new(0);
        let holdings = info.holdings(me, &snapshot);
        let settlers = info.goal("settlers").unwrap();
        let cities = &goals_panel::steps(&settlers.requires, &holdings)[0];
        assert_eq!(cities.progress, Some((0, 2)));
        assert_eq!(cities.text, settlers.requires[0].describe());
        let road = info.goal("trade_route").unwrap();
        assert!(goals_panel::steps(&road.requires, &holdings)[0]
            .progress
            .is_none());
        let sophia = info.building_def(BuildingType::HagiaSophia).unwrap();
        assert_eq!(
            goals_panel::steps(&sophia.requires, &holdings)[0].progress,
            Some((0, 2))
        );
    }

    fn pin_view(id: &str) -> PinView {
        PinView {
            pin: Pin::Goal(id.to_owned()),
            title: "Settlers".to_owned(),
            steps: vec![
                goals_panel::Step {
                    text: "2 cities".to_owned(),
                    met: false,
                    progress: Some((1, 2)),
                },
                goals_panel::Step {
                    text: "A trade road".to_owned(),
                    met: true,
                    progress: None,
                },
            ],
        }
    }

    fn pass(
        ctx: &egui::Context,
        size: egui::Vec2,
        settings: &Settings,
        events: Vec<egui::Event>,
        pins: &[PinView],
    ) -> PinsHit {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            events,
            ..Default::default()
        });
        super::super::limits::start_column(ctx, super::super::top_bar::height(ctx));
        let hit = show_pins(ctx, pins, settings);
        ctx.end_pass().drop_without_applying_deltas();
        hit
    }

    #[test]
    fn pinned_rows_clear_both_huds_and_unpin_is_a_button() {
        let ctx = egui::Context::default();
        let pins = vec![pin_view("a"), pin_view("b"), pin_view("c")];
        for hud_layout in [
            crate::settings::HudLayout::Crown,
            crate::settings::HudLayout::Classic,
        ] {
            let settings = Settings {
                hud_layout,
                ..Default::default()
            };
            for size in [
                egui::vec2(1366.0, 768.0),
                egui::vec2(960.0, 600.0),
                egui::vec2(800.0, 480.0),
                egui::vec2(640.0, 360.0),
            ] {
                let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
                let hud = super::super::bar_layout(screen, &settings);
                pass(&ctx, size, &settings, vec![], &pins);
                let hit = pass(&ctx, size, &settings, vec![], &pins);
                let ceiling = hud.minimap.top().min(hud.panel_top()) - 10.0;
                assert!(
                    hit.panel.bottom() <= ceiling + 0.5,
                    "{hud_layout:?} {size} bottom {} ceiling {ceiling}",
                    hit.panel.bottom()
                );
                assert!(hit.panel.top() + 0.5 >= super::super::top_bar::height(&ctx));
                assert!((size.x - hit.panel.right() - 6.0).abs() < 1.5);
                assert!(hit.panel.width() <= WIDTH + 28.0);
                assert_eq!(hit.unpins.len(), 3);
                assert!(hit.unpins[0].top() - hit.panel.top() < 16.0);
                assert!(hit.panel.contains_rect(hit.unpins[0]));
                let column = super::super::limits::below_column(&ctx, 0.0) - 8.0;
                assert!((column - hit.panel.bottom()).abs() < 1.0);
            }
        }
        let settings = Settings::default();
        let size = egui::vec2(1280.0, 720.0);
        pass(&ctx, size, &settings, vec![], &pins[..1]);
        let one = pass(&ctx, size, &settings, vec![], &pins[..1]);
        assert!(one.panel.height() < 130.0, "{:?}", one.panel);
        pass(&ctx, size, &settings, vec![], &pins);
        let hit = pass(&ctx, size, &settings, vec![], &pins);
        assert!(hit.panel.height() > one.panel.height());
        assert!(hit.panel.contains_rect(hit.unpins[2]));
        let at = hit.unpins[0].center();
        let press = |pressed| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };
        pass(
            &ctx,
            size,
            &settings,
            vec![egui::Event::PointerMoved(at)],
            &pins,
        );
        pass(&ctx, size, &settings, press(true), &pins);
        let hit = pass(&ctx, size, &settings, press(false), &pins);
        assert_eq!(hit.removed, Some(Pin::Goal("a".to_owned())));
    }
}
