//! Who goes into a castle when enemies come, and when they come out again.
use super::assault::RIVAL;
use super::*;
use UnitType::{Archer, Infantry};

/// A town with a castle 10 tiles east of it, at peace for a long time yet.
struct Keep {
    t: Table,
    castle: EntityId,
}

impl Keep {
    fn new() -> Self {
        let mut t = Table::new();
        let castle = t.building(BuildingType::Castle, (10., 0.), false);
        Self { t, castle }
    }

    fn soldier(&mut self, unit: UnitType, owner: PlayerId, at: (f32, f32)) -> EntityId {
        let id = self.t.unit(unit, None);
        let u = self.t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (owner, at.0, at.1);
        id
    }

    /// Three of a rival's infantry, `far` tiles from the castle.
    fn attacked_from(&mut self, far: f32) {
        self.t.view.units.retain(|u| u.owner != RIVAL);
        for i in 0..3 {
            self.soldier(Infantry, RIVAL, (10. + far, i as f32 - 1.));
        }
    }

    fn castle(&mut self) -> &mut BuildingView {
        let id = self.castle;
        let mut all = self.t.view.buildings.iter_mut();
        all.find(|b| b.id == id).unwrap()
    }

    fn orders(&self) -> Vec<GameCommand> {
        let profile = AiProfile {
            strategy: Strategy::Isolationist,
            first_attack: 1_000_000,
            ..AiProfile::for_difficulty(AiDifficulty::Hard)
        };
        self.t.decide_as(&profile, 100, &mut fresh())
    }

    /// Whom it sends into the castle.
    fn sent_in(&self) -> Vec<EntityId> {
        let orders = self.orders();
        let into = |order: &GameCommand| match order {
            GameCommand::Garrison { entities, building } => {
                assert_eq!(*building, self.castle);
                Some(entities.clone())
            }
            _ => None,
        };
        orders.iter().filter_map(into).flatten().collect()
    }

    fn lets_them_out(&self) -> bool {
        let out = |order: &GameCommand| match order {
            GameCommand::Ungarrison { building } => *building == self.castle,
            _ => false,
        };
        self.orders().iter().any(out)
    }
}

#[test]
fn archers_at_hand_go_into_a_castle_that_enemies_come_for() {
    let mut k = Keep::new();
    let near = [(4., 0.), (6., 3.), (7., -3.)].map(|at| k.soldier(Archer, ME, at));
    k.soldier(Archer, ME, (-12., 0.));
    let infantry = k.soldier(Infantry, ME, (6., 0.));
    k.attacked_from(8.);
    let mut inside = k.sent_in();
    inside.sort();
    assert_eq!(inside, near);
    // The infantry meet the enemy in the open, and those who go inside have
    // no other orders.
    let fights = |order: &GameCommand| match order {
        GameCommand::AttackMove { entities, .. } | GameCommand::Move { entities, .. } => {
            assert!(!entities.iter().any(|id| near.contains(id)), "{order:?}");
            entities.contains(&infantry)
        }
        _ => false,
    };
    assert!(k.orders().iter().any(fights));

    // Two are no reason to hide, nor are three who only pass by.
    k.attacked_from(11.);
    assert_eq!(k.sent_in().len(), 3);
    let last = k.t.view.units.iter().rposition(|u| u.owner == RIVAL);
    k.t.view.units.remove(last.unwrap());
    assert!(k.sent_in().is_empty());
    k.attacked_from(-24.);
    assert!(k.sent_in().is_empty());
}

#[test]
fn a_castle_takes_no_more_than_it_has_room_for_and_the_nearest_first() {
    let mut k = Keep::new();
    let [_, near] = [(1., 0.), (6., 0.)].map(|at| k.soldier(Archer, ME, at));
    let castle = k.castle;
    for _ in 0..9 {
        let id = k.soldier(Archer, ME, (10., 0.));
        let mut all = k.t.view.units.iter_mut();
        all.find(|u| u.id == id).unwrap().inside = Some(castle);
    }
    k.attacked_from(8.);
    assert_eq!(k.sent_in(), [near]);
}

#[test]
fn nobody_goes_into_a_castle_that_is_not_theirs_to_use_yet() {
    for spoil in [
        |b: &mut BuildingView| b.under_construction = true,
        |b: &mut BuildingView| b.assimilating = true,
        |b: &mut BuildingView| b.owner = RIVAL,
    ] {
        let mut k = Keep::new();
        k.soldier(Archer, ME, (6., 0.));
        k.attacked_from(8.);
        assert_eq!(k.sent_in().len(), 1);
        spoil(k.castle());
        assert!(k.sent_in().is_empty());
    }
}

#[test]
fn they_come_out_once_the_enemies_are_gone() {
    let mut k = Keep::new();
    let archer = k.soldier(Archer, ME, (10., 0.));
    let castle = k.castle;
    // Nobody inside, nobody to let out.
    assert!(!k.lets_them_out());
    let mut all = k.t.view.units.iter_mut();
    all.find(|u| u.id == archer).unwrap().inside = Some(castle);
    // They stay while anybody is about, even a little further off than
    // whoever makes them go in.
    k.attacked_from(8.);
    assert!(!k.lets_them_out());
    k.attacked_from(-15.);
    assert!(!k.lets_them_out());
    // Its whole army is in there: it comes out all the same.
    k.t.view.units.retain(|u| u.owner != RIVAL);
    assert!(k.lets_them_out());
}

#[test]
fn a_castle_goes_up_where_trees_leave_room_for_one() {
    // Every spot on its tidy grid is too near a tree for its own liking, but
    // there is room between them.
    let mut t = Table::new();
    let keep_clear = |x: f32, z: f32| x.abs() < 5. && z.abs() < 5.;
    for (row, column) in (-4..=4).flat_map(|r| (-4..=4).map(move |c| (r, c))) {
        let (x, z) = ((6 * column + 1) as f32, (6 * row + 1) as f32);
        if !keep_clear(x, z) {
            t.node(ResourceType::Wood, x, z);
        }
    }
    t.building(BuildingType::Barracks, (4., -4.), false);
    let builder = t.citizen(Task::Idle);
    in_age(&mut t, "medieval_age");
    t.state.resources = ResourceBundle::splat(1000);
    let profile = AiProfile::for_difficulty(AiDifficulty::Hard);
    let orders = turn_orders_as(&t, &profile, |turn| {
        let def = turn.def(BuildingType::Castle).unwrap();
        assert_eq!(turn.find_site_in(def, turn.towns().next()), None);
        turn.idle.push(builder);
        assert_eq!(turn.fortify(), Progress::Ordered);
    });
    assert_eq!(laid(&t, &orders), [BuildingType::Castle]);
}
