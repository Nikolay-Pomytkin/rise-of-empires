//! Forecasts belong to the selected army. Rebuild on strategic orders and
//! restoration, never on mouse movement, zoom or an egui layout pass.
use super::*;
use std::collections::{BTreeMap, VecDeque};

#[derive(Default)]
pub(super) struct Routes {
    pub attacks: BTreeMap<String, Forecast>,
    // A committed battle stays visible while the player decides how to fight it.
    pub pending: bool,
    // Destination -> shortest friendly path, including both endpoints.
    pub moves: BTreeMap<String, Vec<String>>,
    pub era: u8,
    pub age: u8,
    pub strengths: BTreeMap<String, u8>,
    // Present only on the live strategic map, never during a turn replay.
    pub supplies: Option<shared::ResourceBundle>,
    pub prizes: BTreeMap<String, Card>,
}

pub(super) struct Forecast {
    pub battle: Battle,
    pub plan: Result<Option<Encounter>, String>,
}

impl Routes {
    pub fn new(board: &Board, run: &Run, source: Option<&str>, age: &sim::AgeDef) -> Self {
        let c = &run.campaign;
        let mut routes = Self {
            era: age.era,
            age: age.order as u8,
            strengths: board
                .provinces()
                .keys()
                .map(|id| (id.clone(), c.strength(board, id)))
                .collect(),
            supplies: Some(c.supplies(board, &c.human)),
            prizes: board
                .provinces()
                .keys()
                .filter(|id| c.position.owner(id) != Some(&c.human))
                .filter_map(|id| c.prize(id).map(|card| (id.clone(), card)))
                .collect(),
            ..default()
        };
        let mut add = |battle: Battle| {
            let plan = if battle.instant.is_some() {
                Ok(None)
            } else {
                run.plan(&battle).map(Some)
            };
            routes
                .attacks
                .insert(battle.expedition.to.clone(), Forecast { battle, plan });
        };
        if let Some(battle) = c.pending() {
            routes.pending = true;
            add(battle.clone());
            return routes;
        }
        let Some(from) = source else { return routes };
        for to in board.provinces()[from].routes.keys() {
            if let Ok(battle) = c.preview(board, from, to) {
                add(battle);
            }
        }

        // can_move decides legality. Walk the graph only to draw the actual
        // legs of a march, including intermediate occupied provinces.
        if !c.move_used() {
            routes.moves = friendly_paths(board, &c.position, from);
            routes
                .moves
                .retain(|to, _| c.can_move(board, from, to).is_ok());
        }
        routes
    }

    pub fn reaches(&self, id: &str) -> bool {
        self.attacks.contains_key(id) || self.moves.contains_key(id)
    }
}

pub(super) fn friendly_paths(
    board: &Board,
    position: &Position,
    from: &str,
) -> BTreeMap<String, Vec<String>> {
    let mut paths = BTreeMap::new();
    let mut queue = VecDeque::from([vec![from.to_owned()]]);
    let mut seen = std::collections::BTreeSet::from([from]);
    while let Some(path) = queue.pop_front() {
        for to in board.provinces()[path.last().unwrap()].routes.keys() {
            if position.owner(to) != position.owner(from) || !seen.insert(to) {
                continue;
            }
            let mut next = path.clone();
            next.push(to.clone());
            paths.insert(to.clone(), next.clone());
            queue.push_back(next);
        }
    }
    paths
}
