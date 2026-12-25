//! What an opponent does with those a raid has left it.
use super::*;

/// A town past its opening that `had` trained that many citizens: a
/// barracks, a farm with room for two, a lumber camp and a mine.
struct Town {
    t: Table,
    farm: EntityId,
    camp: EntityId,
    mine: EntityId,
}

fn town(had: u32) -> Town {
    let mut t = Table::new();
    t.building(BuildingType::Barracks, (6., -6.), false);
    let farm = t.building(BuildingType::Farm, (6., 0.), false);
    let camp = t.building(BuildingType::LumberCamp, (-5., -5.), false);
    let mine = t.building(BuildingType::Mine, (5., 5.), false);
    t.state.ordered.insert(UnitType::Citizen, had);
    Town {
        t,
        farm,
        camp,
        mine,
    }
}

const LEVELS: [AiDifficulty; 3] = [AiDifficulty::Easy, AiDifficulty::Medium, AiDifficulty::Hard];

#[test]
fn somebody_grows_the_food_it_lacks_for_another_citizen() {
    for level in LEVELS {
        let mut it = town(1);
        let hands = [
            it.t.worker(it.camp, 0),
            it.t.worker(it.camp, 1),
            it.t.worker(it.mine, 0),
            it.t.worker(it.mine, 1),
        ];
        // Its next citizen costs 51 food.
        it.t.resources(50, 100, 100);
        let sent = work_orders(&it.t.decide(level));
        assert_eq!(sent, vec![(hands[0], it.farm)], "{level:?}");
        // It can pay for one, or somebody is on the way to the farm.
        it.t.resources(51, 100, 100);
        assert!(work_orders(&it.t.decide(level)).is_empty(), "{level:?}");
        it.t.resources(50, 100, 100);
        let farm = Task::Work {
            building: it.farm,
            slot: 0,
        };
        it.t.view.units[0].task = Some(farm);
        assert!(work_orders(&it.t.decide(level)).is_empty(), "{level:?}");
    }
}

#[test]
fn whoever_a_raid_has_left_grows_food_until_there_are_enough_again() {
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let mut it = town(20);
        // One without work, one in the woods, one in the mine.
        let miner = it.t.worker(it.mine, 0);
        let cutter = it.t.worker(it.camp, 0);
        let idle = it.t.citizen(Task::Idle);
        it.t.resources(0, 0, 0);
        // The farm has room for two, and there is no wood for another: the
        // third stays where it is, unless nobody cuts any.
        let sent = work_orders(&it.t.decide(level));
        assert_eq!(sent, vec![(idle, it.farm), (miner, it.farm)], "{level:?}");
        it.t.view.units.retain(|u| u.id != cutter);
        let other = it.t.worker(it.mine, 1);
        let sent = work_orders(&it.t.decide(level));
        let all = [(idle, it.farm), (miner, it.farm), (other, it.camp)];
        assert_eq!(sent, all, "{level:?}");
        // With wood it goes to build a farm.
        it.t.resources(0, 60, 0);
        let laid = it.t.foundations(&it.t.decide(level));
        assert_eq!(laid, vec![(BuildingType::Farm, vec![other])], "{level:?}");
        // As many as in its opening, and they do as before.
        it.t.resources(0, 0, 0);
        let few = AiProfile::for_difficulty(level).citizens as usize;
        while it.t.view.units.len() < few {
            it.t.worker(it.camp, 0);
        }
        let sent = work_orders(&it.t.decide(level));
        assert_eq!(sent, vec![(idle, it.farm)], "{level:?}");
    }
}

#[test]
fn whoever_grows_food_is_not_sent_to_a_site_somebody_died_at() {
    for level in LEVELS {
        let mut it = town(20);
        let farmers = [it.t.worker(it.farm, 0), it.t.worker(it.farm, 1)];
        let library = it.t.building(BuildingType::Library, (-6., 2.), true);
        it.t.resources(0, 0, 0);
        assert!(work_orders(&it.t.decide(level)).is_empty(), "{level:?}");
        // One that has lost nobody goes on building.
        it.t.state.ordered.insert(UnitType::Citizen, 0);
        let sent = work_orders(&it.t.decide(level));
        assert_eq!(sent, vec![(farmers[0], library)], "{level:?}");
    }
}

/// Whether it trains a soldier.
fn musters(orders: &[GameCommand]) -> bool {
    let soldier = |c: &GameCommand| matches!(c, GameCommand::QueueUnit { unit_type, .. } if unit_type.is_military());
    orders.iter().any(soldier)
}

impl Town {
    /// A horseman of somebody else's on its land.
    fn raider(&mut self) -> EntityId {
        let raider = self.t.unit(UnitType::Cavalry, None);
        let u = self.t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (PlayerId(1), 12., 0.);
        raider
    }
}

#[test]
fn another_citizen_waits_until_the_raiders_have_gone() {
    for level in LEVELS {
        let mut it = town(20);
        for slot in 0..2 {
            it.t.worker(it.farm, slot);
        }
        // The next one costs 70 food.
        it.t.resources(130, 100, 0);
        assert!(trains(&it.t.decide(level), UnitType::Citizen), "{level:?}");
        it.raider();
        assert!(!trains(&it.t.decide(level), UnitType::Citizen), "{level:?}");
        // Not with as many soldiers of its own there.
        it.t.unit(UnitType::Infantry, None);
        assert!(trains(&it.t.decide(level), UnitType::Citizen), "{level:?}");
        // Nor for one that has lost nobody.
        it.t.view.units.pop();
        it.t.state.ordered.insert(UnitType::Citizen, 2);
        assert!(trains(&it.t.decide(level), UnitType::Citizen), "{level:?}");
    }
}

#[test]
fn what_another_citizen_costs_stays_in_store_while_there_are_raiders() {
    for level in LEVELS {
        // As many as in its opening: it doesn't start over.
        let mut it = town(20);
        it.t.worker(it.farm, 0);
        for _ in 1..AiProfile::for_difficulty(level).citizens {
            it.t.worker(it.camp, 0);
        }
        // An archer costs 45 food, another citizen 70.
        it.t.resources(110, 100, 0);
        assert!(musters(&it.t.decide(level)), "{level:?}");
        it.raider();
        assert!(!musters(&it.t.decide(level)), "{level:?}");
        it.t.resources(130, 100, 0);
        assert!(musters(&it.t.decide(level)), "{level:?}");
    }
    // Nor does one that starts over spend it once they have gone.
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        let mut it = town(20);
        it.t.worker(it.farm, 0);
        it.t.resources(69, 100, 0);
        assert!(!musters(&it.t.decide(level)), "{level:?}");
        it.t.state.ordered.insert(UnitType::Citizen, 0);
        it.t.resources(49, 100, 0);
        assert!(musters(&it.t.decide(level)), "{level:?}");
    }
}

#[test]
fn soldiers_come_before_anything_else_while_raiders_outnumber_them() {
    // Two raiders at its town, its army elsewhere, and so many soldiers at
    // home and in training.
    let calls_up = |level: AiDifficulty, raiders: u32, at_home: u32, training: u32| {
        let mut it = town(20);
        for slot in 0..AiProfile::for_difficulty(level).citizens {
            it.t.worker([it.farm, it.camp, it.mine][slot as usize % 3], slot / 3);
        }
        // As large as it wants one, so that it trains nobody otherwise.
        for _ in 0..40 {
            it.t.unit(UnitType::Infantry, None);
            let u = it.t.view.units.last_mut().unwrap();
            (u.x, u.z) = (200., 200.);
        }
        for _ in 0..raiders {
            it.raider();
        }
        for _ in 0..at_home {
            it.t.unit(UnitType::Infantry, None);
        }
        it.t.building(BuildingType::Barracks, (-6., 6.), false);
        let barracks = it.t.view.buildings.last_mut().unwrap();
        for _ in 0..training {
            let soldier = QueueKind::Unit(UnitType::Infantry);
            barracks.queue.push((soldier, 1));
        }
        it.t.state.population_cap = it.t.state.population + 20;
        it.t.resources(400, 400, 0);
        it.t.state.current_age = shared::AgeId::new(&it.t.data.tech_tree.ages[1].id);
        musters(&it.t.decide(level))
    };
    for level in [AiDifficulty::Medium, AiDifficulty::Hard] {
        assert!(!calls_up(level, 0, 0, 0), "{level:?}");
        // Three make up for two raiders, those in training counted.
        let calls = [(0, 0), (0, 2), (1, 1), (0, 3), (1, 2)]
            .map(|(at_home, training)| calls_up(level, 2, at_home, training));
        assert_eq!(calls, [true, true, true, false, false], "{level:?}");
        // As many at home as there are raiders see to them alone.
        assert!(!calls_up(level, 2, 2, 0), "{level:?}");
    }
    // Easy goes on as it is.
    assert!(!calls_up(AiDifficulty::Easy, 2, 0, 0));
}
