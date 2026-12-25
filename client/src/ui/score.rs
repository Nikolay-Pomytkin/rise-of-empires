//! One number for how far an empire has come, shown for every empire in the
//! empires panel.
//!
//! Presentation only: worked out from snapshots and never fed to the sim.

use shared::{BuildingType, EntitySnapshot, EntityType, PlayerSnapshot, ResourceBundle};

/// Points for each part of an empire. [`Score::total`] adds them up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Score {
    /// One point for every 10 resources in store.
    pub stockpile: u32,
    /// One point for every 2 resources a minute the workers produce.
    pub income: u32,
    /// 10 points for each unit of population.
    pub population: u32,
    /// 5 more for each soldier.
    pub army: u32,
    /// One point for every 10 resources spent on finished buildings.
    pub buildings: u32,
    /// 150 points for each age advanced and 30 for each technology.
    pub progress: u32,
}

impl Score {
    /// Score `player` from the entities in a snapshot. `cost` gives a
    /// building's price, and `age` is the player's age (1 for the first).
    pub fn of(
        player: &PlayerSnapshot,
        entities: &[EntitySnapshot],
        cost: impl Fn(BuildingType) -> Option<ResourceBundle>,
        age: u32,
    ) -> Self {
        let mut army = 0;
        let mut invested = 0u32;
        for entity in entities.iter().filter(|e| e.owner == Some(player.id)) {
            match entity.entity_type {
                EntityType::Unit(unit) if unit.is_military() => army += 5,
                EntityType::Building(building) if entity.construction.is_none() => {
                    invested = invested.saturating_add(cost(building).map_or(0, |c| total(&c)));
                }
                _ => {}
            }
        }
        Self {
            stockpile: total(&player.resources) / 10,
            income: total(&player.income) / 2,
            population: player.population * 10,
            army,
            buildings: invested / 10,
            progress: age.saturating_sub(1) * 150 + player.researched_techs.len() as u32 * 30,
        }
    }

    pub fn total(&self) -> u32 {
        self.stockpile + self.income + self.population + self.army + self.buildings + self.progress
    }

    /// Each part with its name, for a tooltip.
    pub fn parts(&self) -> [(&'static str, u32); 6] {
        [
            ("Population", self.population),
            ("Army", self.army),
            ("Buildings", self.buildings),
            ("Income", self.income),
            ("Stockpile", self.stockpile),
            ("Ages and technologies", self.progress),
        ]
    }
}

fn total(bundle: &ResourceBundle) -> u32 {
    bundle.total()
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AgeId, EntityId, PlayerId, UnitType};

    fn player() -> PlayerSnapshot {
        PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::new(200, 300, 0),
            population: 4,
            population_cap: 5,
            current_age: AgeId::new("ancient_age"),
            researched_techs: vec![],
            storage: ResourceBundle::new(500, 500, 500),
            income: ResourceBundle::new(60, 48, 0),
            ordered: vec![],
            status: Default::default(),
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            trade_roads: vec![],
            ruler: None,
            rares: Vec::new(),
            looted: shared::ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }
    }

    fn entity(id: u64, entity_type: EntityType, owner: u8, building: bool) -> EntitySnapshot {
        EntitySnapshot {
            id: EntityId(id),
            entity_type,
            position: [0.0; 3],
            owner: Some(PlayerId(owner)),
            health: None,
            selected_by: vec![],
            citizen: None,
            production_queue: None,
            construction: (!building).then_some(0.5),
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

    fn cost(building: BuildingType) -> Option<ResourceBundle> {
        Some(match building {
            BuildingType::TownCenter => ResourceBundle::new(0, 300, 150),
            _ => ResourceBundle::new(0, 60, 0),
        })
    }

    #[test]
    fn every_part_counts() {
        let mut me = player();
        let entities = vec![
            entity(1, EntityType::Building(BuildingType::TownCenter), 1, true),
            entity(2, EntityType::Building(BuildingType::Farm), 1, true),
            // Unfinished, and someone else's: neither counts.
            entity(3, EntityType::Building(BuildingType::Farm), 1, false),
            entity(4, EntityType::Building(BuildingType::TownCenter), 2, true),
            entity(5, EntityType::Unit(UnitType::Archer), 1, true),
            entity(6, EntityType::Unit(UnitType::Citizen), 1, true),
        ];
        let score = Score::of(&me, &entities, cost, 1);
        assert_eq!(
            score,
            Score {
                stockpile: 50,
                income: 54,
                population: 40,
                army: 5,
                buildings: 51,
                progress: 0,
            }
        );
        assert_eq!(score.total(), 200);

        me.researched_techs = vec!["irrigation".into(), "masonry".into()];
        assert_eq!(Score::of(&me, &entities, cost, 2).progress, 150 + 60);
    }

    #[test]
    fn a_growing_empire_scores_more() {
        let small = Score::of(&player(), &[], cost, 1).total();
        let mut bigger = player();
        bigger.population = 10;
        bigger.income = ResourceBundle::new(120, 90, 40);
        assert!(Score::of(&bigger, &[], cost, 1).total() > small);
    }

    #[test]
    fn the_largest_stock_still_adds_up() {
        let mut rich = player();
        rich.resources = ResourceBundle::splat(u32::MAX);
        let score = Score::of(&rich, &[], cost, 1);
        assert_eq!(score.stockpile, u32::MAX / 10);
        assert!(score.total() > score.stockpile);
    }
}
