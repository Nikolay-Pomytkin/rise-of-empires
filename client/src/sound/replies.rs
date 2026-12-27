//! One company answers the local player's orders. Its six short clips are
//! independent of the other seats, and unknown empires keep the usual clicks.
use shared::{EntityId, EntityType, GameCommand, PlayerId, UnitOrder, WorldSnapshot};

use super::{Cue, Requests};
use crate::session::SimSession;

pub(super) struct Company {
    empire: &'static str,
    pub files: [&'static str; 6],
}

macro_rules! company {
    ($id:literal) => {
        Company {
            empire: $id,
            files: [
                concat!("voice_", $id, "_ready"),
                concat!("voice_", $id, "_move"),
                concat!("voice_", $id, "_move_2"),
                concat!("voice_", $id, "_attack"),
                concat!("voice_", $id, "_attack_2"),
                concat!("voice_", $id, "_work"),
            ],
        }
    };
}

pub(super) static COMPANIES: [Company; 9] = [
    company!("british"),
    company!("chinese"),
    company!("french"),
    company!("greeks"),
    company!("japanese"),
    company!("koreans"),
    company!("romans"),
    company!("russians"),
    company!("spanish"),
];

impl Company {
    pub(super) fn local(session: &SimSession, viewer: PlayerId) -> Option<&'static Self> {
        if session.watching() || session.player != viewer {
            return None;
        }
        let player = session
            .current
            .as_ref()?
            .players
            .iter()
            .find(|p| p.id == viewer)?;
        let empire = &player.ruler.as_ref()?.empire.0;
        COMPANIES.iter().find(|company| company.empire == empire)
    }

    pub(super) fn lines(&self, cue: Cue) -> &[&'static str] {
        match cue {
            Cue::Ready => &self.files[..1],
            Cue::March => &self.files[1..3],
            Cue::Charge => &self.files[3..5],
            Cue::Labour => &self.files[5..],
            _ => &[],
        }
    }
}

impl Cue {
    /// Use the actual recipients, even when selection changes in this frame.
    /// A queue gets its answer when clicked, never when the sim takes it up.
    pub(crate) fn reply_to(command: &GameCommand) -> Option<(EntityId, Self)> {
        use GameCommand::*;
        let units = match command {
            Queue { units, .. } => units,
            _ => command.redirects()?,
        };
        let cue = match command {
            Attack { .. }
            | AttackMove { .. }
            | Queue {
                order: UnitOrder::Attack(_) | UnitOrder::AttackMove { .. },
                ..
            } => Self::Charge,
            Move { .. }
            | Patrol { .. }
            | Explore { .. }
            | Garrison { .. }
            | Queue {
                order:
                    UnitOrder::Move { .. }
                    | UnitOrder::Patrol { .. }
                    | UnitOrder::Explore
                    | UnitOrder::Garrison(_),
                ..
            } => Self::March,
            Stop { .. } => return None,
            _ => Self::Labour,
        };
        Some((*units.first()?, cue))
    }

    pub(super) const fn spoken(self) -> bool {
        matches!(
            self,
            Self::Ready | Self::March | Self::Charge | Self::Labour
        )
    }
}

impl Requests {
    pub(super) fn reply(&mut self, world: &WorldSnapshot, me: PlayerId, id: EntityId, cue: Cue) {
        if let Ok(index) = world.entities.binary_search_by_key(&id, |entity| entity.id) {
            let unit = &world.entities[index];
            if unit.owner == Some(me) && matches!(unit.entity_type, EntityType::Unit(_)) {
                self.notify(cue);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::SelectionState;
    use crate::sound::{Listener, Scene};
    use crate::ui::BattleNews;
    use bevy::prelude::*;
    use shared::{AiDifficulty, Ruler, SkirmishSetup};

    #[test]
    fn every_empire_has_a_distinct_set_of_short_replies() {
        let empires = sim::load_empire_data();
        assert_eq!(empires.empires.len(), COMPANIES.len());
        let mut files = std::collections::HashSet::new();
        for empire in empires.all_empires() {
            let company = COMPANIES.iter().find(|c| c.empire == empire.id.0).unwrap();
            for cue in Cue::all().filter(|cue| cue.spoken()) {
                assert!(!company.lines(cue).is_empty());
                for line in company.lines(cue) {
                    assert!(files.insert(*line));
                }
            }
        }
        assert_eq!(files.len(), 54);
    }

    #[test]
    fn only_units_of_the_local_player_answer_once_even_when_queued() {
        let mut session = SimSession::default();
        let setup = SkirmishSetup {
            rulers: vec![Some(Ruler {
                empire: "romans".into(),
                leader: "augustus".into(),
            })],
            ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
        };
        session.start_skirmish(20, 101, &setup);
        let me = session.player;
        let other = PlayerId(2);
        let mut scene = Scene::default();
        let mut selection = SelectionState::default();
        let world = session.current.as_ref().unwrap();
        let ids = |player, units| {
            world
                .entities
                .iter()
                .filter(|e| {
                    e.owner == Some(player) && matches!(e.entity_type, EntityType::Unit(_)) == units
                })
                .map(|e| e.id)
                .collect::<Vec<_>>()
        };
        let mine = ids(me, true);
        let theirs = ids(other, true);
        let building = ids(me, false)[0];
        assert!(!mine.is_empty() && !theirs.is_empty());
        let read = |scene: &mut Scene, session: &SimSession, selection: &SelectionState| {
            let mut requests = Requests::default();
            scene.collect(
                session,
                selection,
                &BattleNews::default(),
                None,
                None,
                &Listener {
                    center: Vec2::ZERO,
                    half: Vec2::splat(200.),
                    zoom: 1.0,
                },
                std::iter::empty(),
                &mut requests,
            );
            requests
                .best
                .into_keys()
                .filter(|cue| cue.spoken())
                .collect::<Vec<_>>()
        };
        assert!(read(&mut scene, &session, &selection).is_empty());
        assert_eq!(scene.company.unwrap().files[0], "voice_romans_ready");
        selection.select(theirs.clone());
        assert!(read(&mut scene, &session, &selection).is_empty());
        selection.select(vec![building]);
        assert!(read(&mut scene, &session, &selection).is_empty());
        selection.select(mine.clone());
        assert_eq!(read(&mut scene, &session, &selection), [Cue::Ready]);
        selection.clear();
        for (order, cue) in [
            (
                UnitOrder::Move {
                    x: 1.,
                    z: 2.,
                    facing: None,
                },
                Cue::March,
            ),
            (UnitOrder::Attack(theirs[0]), Cue::Charge),
            (UnitOrder::AttackMove { x: 1., z: 2. }, Cue::Charge),
            (UnitOrder::Work(building), Cue::Labour),
        ] {
            session.feedback.issued(
                &GameCommand::Queue {
                    units: mine.clone(),
                    order,
                },
                Some(world),
            );
            assert_eq!(read(&mut scene, &session, &selection), [cue]);
            assert!(read(&mut scene, &session, &selection).is_empty());
        }
        for entities in [theirs.clone(), vec![building], mine.clone()] {
            let refused = entities == mine;
            session.feedback.issued(
                &GameCommand::Attack {
                    entities,
                    target: theirs[0],
                },
                Some(world),
            );
            if refused {
                session.feedback.refuse();
            }
            assert!(read(&mut scene, &session, &selection).is_empty());
        }
        selection.active_player = other;
        assert!(read(&mut scene, &session, &selection).is_empty());
        selection.select(theirs);
        assert!(read(&mut scene, &session, &selection).is_empty());
        assert!(scene.company.is_none());
    }
}
