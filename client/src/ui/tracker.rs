//! Pinned goals and buildings: up to [`MOST_PINS`] things the player is
//! working toward, each with its checklist, kept on screen under the
//! limits strip. A building's requirements are pinned by a right click on
//! its tile on the build menu; a goal from the goals panel. A pin goes by
//! itself once it is met (a building with nothing left to ask, with a
//! notice; a goal reached, or a race someone else won, which the news
//! tells already) or can't be any more (a wonder someone has finished, or
//! the player is building already). Presentation only: pins are kept in a
//! saved match (`SavedView::pins`) and forgotten when a new one starts or
//! the match is left.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{Align2, RichText};
use serde::{Deserialize, Serialize};
use shared::{BuildingType, EntityType, PlayerId, WorldSnapshot};

use super::goals_panel::{goal_state, GoalState, GoalsPanel};
use super::theme::{self, palette};
use crate::input::SelectionState;
use crate::session::{Checked, MatchInfo, SimSession};

/// The most things pinned at once. Pinning another lets the oldest go.
pub const MOST_PINS: usize = 3;
/// The tracker's width.
const WIDTH: f32 = 240.0;
/// Space between the limits strip and the tracker.
const BELOW_STRIP: f32 = 6.0;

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

/// Where a pin stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Still being worked toward: its title and checklist.
    Open(String, Vec<Checked>),
    /// Everything it asks is there: a building ready to lay. Its name.
    Met(String),
    /// Nothing left to track: a goal reached or closed, or something this
    /// match doesn't have (no requirements, no goals).
    Gone,
}

/// Where `pin` stands for `me` in `snapshot`.
pub fn standing(pin: &Pin, info: &MatchInfo, me: PlayerId, snapshot: &WorldSnapshot) -> Standing {
    let holdings = info.holdings(me, snapshot);
    match pin {
        Pin::Building(building) => {
            let Some(def) = info.building_def(*building) else {
                return Standing::Gone;
            };
            // A wonder that is no longer theirs to lay: its requirements,
            // met later, would be told as news of something they can't build.
            if def.is_wonder() && wonder_taken(*building, me, snapshot) {
                return Standing::Gone;
            }
            let checklist = info.checklist(*building, &holdings);
            if checklist.is_empty() {
                Standing::Gone
            } else if checklist.iter().all(|line| line.met) {
                Standing::Met(def.name.clone())
            } else {
                Standing::Open(def.name.clone(), checklist)
            }
        }
        Pin::Goal(id) => {
            let Some(goal) = info.goal(id) else {
                return Standing::Gone;
            };
            match goal_state(goal, me, snapshot) {
                GoalState::Open => {
                    Standing::Open(goal.name.clone(), info.goal_checklist(goal, &holdings))
                }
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
    pins.pins
        .retain(|pin| match standing(pin, info, me, snapshot) {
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
    let top = ctx
        .data(|data| data.get_temp::<f32>(egui::Id::new(super::limits::PANEL_BOTTOM)))
        .unwrap_or(30.0);
    let mut unpin = None;
    egui::Area::new(egui::Id::new("pin_tracker"))
        .anchor(Align2::RIGHT_TOP, [-6.0, top + BELOW_STRIP])
        .show(ctx, |ui| {
            let tracker = theme::hud_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 1.0;
                for (index, pin) in pins.pins.iter().enumerate() {
                    let Standing::Open(title, checklist) = standing(pin, info, me, snapshot) else {
                        continue;
                    };
                    if index > 0 {
                        ui.add_space(5.0);
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(title)
                                .color(palette::GOLD)
                                .size(12.5)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let close = ui.add(
                                egui::Label::new(
                                    RichText::new("×").color(palette::PARCHMENT_DIM).size(14.0),
                                )
                                .sense(egui::Sense::click()),
                            );
                            if close.on_hover_text("Unpin").clicked() {
                                unpin = Some(pin.clone());
                            }
                        });
                    });
                    for line in checklist {
                        let (mark, colour) = if line.met {
                            ("✔", palette::BONUS)
                        } else {
                            ("•", palette::PARCHMENT)
                        };
                        ui.label(
                            RichText::new(format!("{mark} {}", line.text))
                                .color(colour)
                                .size(11.5),
                        );
                    }
                }
            });
            super::limits::column_reaches(ui.ctx(), tracker.response.rect.bottom());
        });
    if let Some(pin) = unpin {
        pins.toggle(pin);
    }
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
        // The Hagia Sophia asks for temples in two cities: open.
        let sophia = Pin::Building(BuildingType::HagiaSophia);
        assert!(matches!(
            standing(&sophia, &info, me, &snapshot),
            Standing::Open(_, lines) if !lines.is_empty()
        ));
        // A farm asks for nothing: nothing to track.
        assert_eq!(
            standing(&Pin::Building(BuildingType::Farm), &info, me, &snapshot),
            Standing::Gone
        );
        // A goal the match has, and one it hasn't.
        assert!(matches!(
            standing(&Pin::Goal("settlers".to_owned()), &info, me, &snapshot),
            Standing::Open(..)
        ));
        assert_eq!(
            standing(&Pin::Goal("no_such_goal".to_owned()), &info, me, &snapshot),
            Standing::Gone
        );
        // Without goals, a goal pinned is gone.
        let none = shared::SkirmishSetup {
            goals: false,
            ..setup
        };
        let info = MatchInfo::new(7, &none, Default::default());
        assert_eq!(
            standing(&Pin::Goal("settlers".to_owned()), &info, me, &snapshot),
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
        let with = |entity: shared::EntitySnapshot| {
            let mut snapshot = WorldSnapshot::new(0);
            snapshot.entities.push(entity);
            snapshot
        };

        // A rival's foundation leaves the race open.
        let racing = with(building(9, BuildingType::HagiaSophia, rival, Some(0.5)));
        assert!(matches!(
            standing(&sophia, &info, me, &racing),
            Standing::Open(..)
        ));
        // Finished by a rival, or by the player.
        for owner in [rival, me] {
            let built = with(building(9, BuildingType::HagiaSophia, owner, None));
            assert_eq!(standing(&sophia, &info, me, &built), Standing::Gone);
        }
        // The player's own foundation: one is all they may have.
        let laid = with(building(9, BuildingType::HagiaSophia, me, Some(0.1)));
        assert_eq!(standing(&sophia, &info, me, &laid), Standing::Gone);
        // Another wonder built changes nothing for this one.
        let other = with(building(9, BuildingType::GreatPyramid, rival, None));
        assert!(matches!(
            standing(&sophia, &info, me, &other),
            Standing::Open(..)
        ));
    }
}
