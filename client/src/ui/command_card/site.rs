//! The card of a foundation: taking it back, and how to help it along.
//!
//! The tiles promise what the sim pays, by the same rule
//! (`shared::foundation_refund`) and no more than there is room for in
//! store. A piece of wall has a second tile for the rest of its wall, which
//! is laid many pieces at a time.

use std::collections::BTreeMap;

use sim::UnderConstruction;

use super::*;

/// Something to take back: foundations, and what comes back for them.
struct Offer {
    title: String,
    /// What goes, at the top of the tooltip.
    what: String,
    sites: Vec<EntityId>,
    /// What reaches the stores, and what they have no room for.
    back: ResourceBundle,
    lost: ResourceBundle,
}

/// The foundations selected, and what can be done with them.
pub(super) struct Site {
    offers: Vec<Offer>,
    /// How to help it along, beside the tiles.
    pub note: String,
}

impl Site {
    /// The card for `mine`, the player's own things selected, if every one of
    /// them is a foundation that can be taken back.
    pub fn of(
        mine: &[&EntitySnapshot],
        snapshot: &WorldSnapshot,
        info: &crate::session::MatchInfo,
        player: PlayerId,
    ) -> Option<Self> {
        let first = mine.first()?;
        if !mine.iter().all(|entity| can_go(entity)) {
            return None;
        }
        let stores = snapshot.players.iter().find(|p| p.id == player)?;
        let offer = |title: String, what: String, sites: Vec<EntityId>| {
            let (back, lost) = proceeds(snapshot, info, stores, &sites);
            Offer {
                title,
                what,
                sites,
                back,
                lost,
            }
        };
        let ids: Vec<EntityId> = mine.iter().map(|entity| entity.id).collect();
        let EntityType::Building(kind) = first.entity_type else {
            return None;
        };
        let def = info.building_def(kind)?;
        let mut offers = Vec::new();
        let mut note = "Right-click it with citizens to help build.".to_owned();
        if mine.len() > 1 {
            let many = mine.len();
            offers.push(offer(
                format!("Cancel all {many}"),
                format!("Cancel these {many} foundations"),
                ids,
            ));
            note = "Right-click one with citizens to help build.".to_owned();
        } else if kind.is_wall() {
            offers.push(offer(
                "This piece".to_owned(),
                "Cancel this piece of wall".to_owned(),
                ids,
            ));
            let rest = rest_of_wall(snapshot, player, first.id);
            if rest.len() > 1 {
                let many = rest.len();
                offers.push(offer(
                    format!("All {many}"),
                    format!("Cancel all {many} unbuilt pieces of this wall"),
                    rest,
                ));
            }
        } else {
            offers.push(offer(
                "Cancel".to_owned(),
                format!("Cancel this {}", def.name.to_lowercase()),
                ids,
            ));
            if let Some(most) = def.max_builders {
                note.push_str(&format!(" Only {most} builders at a time speed it up."));
            }
        }
        Some(Self { offers, note })
    }

    /// The Delete key takes back what the first tile does (`input.rs`).
    pub fn tiles(&self, keys: &Keys) -> Vec<Tile> {
        self.offers
            .iter()
            .enumerate()
            .map(|(index, offer)| Tile {
                hotkey: keys.cap(Action::Delete).filter(|_| index == 0),
                ..offer.tile(index == 0, self.offers.len() > 1)
            })
            .collect()
    }

    /// What clicking the tile at `index` orders.
    pub fn order(&self, index: usize) -> Option<GameCommand> {
        let sites = self.offers.get(index)?.sites.clone();
        Some(GameCommand::CancelFoundation { sites })
    }
}

impl Offer {
    fn tile(&self, first: bool, beside_another: bool) -> Tile {
        let nothing = self.back == ResourceBundle::ZERO;
        let mut tooltip = if self.sites.len() > 1 {
            "They are gone at once."
        } else {
            "It is gone at once."
        }
        .to_owned();
        tooltip.push_str(" What is not built yet is paid back, less any damage.");
        if self.lost != ResourceBundle::ZERO {
            tooltip.push_str(&format!(
                " Your stores have no room for {}.",
                in_words(&self.lost)
            ));
        }
        Tile {
            title: self.title.clone(),
            heading: Some(self.what.clone()),
            subtitle: if nothing {
                "Nothing back".to_owned()
            } else {
                String::new()
            },
            refund: (!nothing).then_some(self.back),
            tooltip,
            enabled: true,
            mark: Some(if beside_another && !first {
                Mark::CancelAll
            } else {
                Mark::Cancel
            }),
            ..Default::default()
        }
    }
}

/// Whether the sim takes `entity` back for its owner: a foundation, and not
/// one in a city that is still settling in under them.
fn can_go(entity: &EntitySnapshot) -> bool {
    matches!(entity.entity_type, EntityType::Building(_))
        && entity.construction.is_some()
        && entity.assimilating.is_none()
}

/// What `player` gets back for `sites`, and what their stores have no room
/// for, one site after another as the sim pays them.
fn proceeds(
    snapshot: &WorldSnapshot,
    info: &crate::session::MatchInfo,
    player: &PlayerSnapshot,
    sites: &[EntityId],
) -> (ResourceBundle, ResourceBundle) {
    let mut all = ResourceBundle::ZERO;
    for id in sites {
        let Ok(at) = snapshot.entities.binary_search_by_key(id, |e| e.id) else {
            continue;
        };
        if let Some(refund) = refund(info, &snapshot.entities[at]) {
            all.add(&refund);
        }
    }
    let (mut back, mut lost) = (ResourceBundle::ZERO, ResourceBundle::ZERO);
    for resource in ResourceType::ALL {
        let room = player
            .storage
            .get(resource)
            .saturating_sub(player.resources.get(resource));
        let paid = all.get(resource).min(room);
        back.set(resource, paid);
        lost.set(resource, all.get(resource) - paid);
    }
    (back, lost)
}

/// What the sim pays for the foundation `entity`, before the storage limit.
fn refund(info: &crate::session::MatchInfo, entity: &EntitySnapshot) -> Option<ResourceBundle> {
    let EntityType::Building(kind) = entity.entity_type else {
        return None;
    };
    let def = info.building_def(kind)?;
    // The snapshot has the share that is built. The sim counts in whole
    // steps of the work it takes.
    let total = UnderConstruction::new(def.build_ticks).total;
    let built = (f64::from(entity.construction?) * f64::from(total)).round() as u32;
    Some(shared::foundation_refund(
        &def.cost,
        (built, total),
        entity.health?,
    ))
}

/// The foundations of the wall that `piece` is part of: every piece of
/// `player`'s that joins on to it by an edge or a corner, over finished ones
/// too, and is not finished itself. In id order.
fn rest_of_wall(snapshot: &WorldSnapshot, player: PlayerId, piece: EntityId) -> Vec<EntityId> {
    let tile = |entity: &EntitySnapshot| {
        let [x, _, z] = entity.position;
        (x.round() as i32, z.round() as i32)
    };
    let mut wall: BTreeMap<(i32, i32), &EntitySnapshot> = snapshot
        .entities
        .iter()
        .filter(|entity| entity.owner == Some(player))
        .filter(|entity| matches!(entity.entity_type, EntityType::Building(b) if b.is_wall()))
        .map(|entity| (tile(entity), entity))
        .collect();
    let mut joined: Vec<(i32, i32)> = wall
        .iter()
        .filter(|(_, entity)| entity.id == piece)
        .map(|(at, _)| *at)
        .collect();
    let mut rest = Vec::new();
    while let Some((x, z)) = joined.pop() {
        for beside in (-1..=1).flat_map(|dx| (-1..=1).map(move |dz| (x + dx, z + dz))) {
            if let Some(entity) = wall.remove(&beside) {
                joined.push(beside);
                if can_go(entity) {
                    rest.push(entity.id);
                }
            }
        }
    }
    rest.sort();
    rest
}

/// "30 wood and 20 stone".
fn in_words(amounts: &ResourceBundle) -> String {
    let parts: Vec<String> = cost::parts(amounts)
        .into_iter()
        .map(|(resource, amount)| format!("{amount} {}", resource_word(resource)))
        .collect();
    match parts.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests;
