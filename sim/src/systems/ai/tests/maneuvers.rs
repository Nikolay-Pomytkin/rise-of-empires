//! Exercise the opponent through the same decision boundary as a match.
use super::*;

const RIVAL: PlayerId = PlayerId(1);

fn commander(strategy: Strategy) -> AiProfile {
    AiProfile {
        strategy,
        first_attack: 100,
        soldiers: 9,
        ..AiProfile::for_difficulty(AiDifficulty::Hard)
    }
}

fn army() -> Table {
    let mut t = Table::new();
    t.building(BuildingType::TownCenter, (32., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    for _ in 0..7 {
        t.unit(UnitType::Infantry, None);
    }
    for _ in 0..2 {
        t.unit(UnitType::Cavalry, None);
    }
    t
}

fn orders(commands: &[GameCommand]) -> Vec<EntityId> {
    commands
        .iter()
        .flat_map(|c| match c {
            GameCommand::AttackMove { entities, .. } | GameCommand::Attack { entities, .. } => {
                entities.clone()
            }
            _ => vec![],
        })
        .collect()
}

#[test]
fn four_seats_get_four_repeatable_strategies_within_their_difficulty() {
    for seed in [0, 7, 15, u64::MAX] {
        let mut styles = vec![];
        for seat in 2..=5 {
            let id = PlayerId(seat);
            let mut ai = AiPlayers::default();
            ai.add(id, AiDifficulty::Medium, seed);
            let p = ai.profile(id).unwrap();
            assert_eq!(p, AiProfile::for_opponent(AiDifficulty::Medium, seed, id));
            assert_eq!(
                p.strategy,
                Strategy::for_seat(AiDifficulty::Medium, seed, id)
            );
            assert_ne!(p.strategy, Strategy::Balanced);
            assert!(!styles.contains(&p.strategy));
            styles.push(p.strategy);
            for d in [AiDifficulty::Easy, AiDifficulty::Peaceful] {
                assert_eq!(Strategy::for_seat(d, seed, id), Strategy::Balanced);
            }
        }
    }
}

#[test]
fn horsemen_flank_while_the_reserve_stays_home_and_replacements_wait() {
    for (strategy, main) in [(Strategy::Warmonger, 6), (Strategy::Isolationist, 4)] {
        let mut t = army();
        let mut mind = fresh();
        let profile = commander(strategy);
        assert!(orders(&t.decide_as(&profile, 99, &mut mind)).is_empty());
        let opening = t.decide_as(&profile, 100, &mut mind);
        let riders: Vec<_> = t.view.units[7..].iter().map(|u| u.id).collect();
        assert!(opening.iter().any(|cmd| matches!(
            cmd,
            GameCommand::Move { entities, target_z, .. }
                if entities == &riders && target_z.abs() >= 8.
        )));
        assert_eq!(orders(&opening).len(), main);
        let replacement = t.unit(UnitType::Infantry, None);
        for u in &mut t.view.units[..9] {
            u.moving = true;
        }
        assert!(orders(&t.decide_as(&profile, 120, &mut mind)).is_empty());
        for u in &mut t.view.units[7..9] {
            u.moving = false;
        }
        let follow = orders(&t.decide_as(&profile, 140, &mut mind));
        assert_eq!(follow, riders);
        assert!(!follow.contains(&replacement));
    }
}

#[test]
fn only_staffed_exposed_workplaces_in_sight_draw_a_short_raid() {
    let profile = commander(Strategy::Merchant);
    let mut t = army();
    let mut mind = fresh();
    t.decide_as(&profile, 100, &mut mind);
    for u in &mut t.view.units {
        u.moving = true;
    }
    let farm = t.building(BuildingType::Farm, (24., -6.), false);
    let b = t.view.buildings.last_mut().unwrap();
    b.owner = RIVAL;
    b.slots = Some(2);
    let worker = t.worker(farm, 0);
    let citizen = t.view.units.last_mut().unwrap();
    citizen.owner = RIVAL;
    citizen.x = 24.;
    citizen.z = -6.;
    assert!(
        orders(&t.decide_as(&profile, 120, &mut mind)).is_empty(),
        "beyond sight"
    );
    for u in &mut t.view.units[7..9] {
        u.x = 22.;
        u.z = -6.;
    }
    let worker = t.view.units.iter().position(|u| u.id == worker).unwrap();
    t.view.units[worker].task = Some(Task::Idle);
    assert!(
        orders(&t.decide_as(&profile, 140, &mut mind)).is_empty(),
        "empty"
    );
    t.view.units[worker].task = Some(Task::Work {
        building: farm,
        slot: 0,
    });
    t.unit(UnitType::Archer, None);
    let archer = t.view.units.last_mut().unwrap();
    archer.owner = RIVAL;
    archer.x = 24.;
    archer.z = -6.;
    assert!(
        orders(&t.decide_as(&profile, 160, &mut mind)).is_empty(),
        "guarded"
    );
    t.view.units.pop();
    let raid = t.decide_as(&profile, 180, &mut mind);
    assert!(raid.iter().any(|cmd| matches!(
        cmd,
        GameCommand::Attack { target, entities }
            if *target == farm && entities.len() == 2
    )));
    for u in &mut t.view.units[7..9] {
        u.engaged = true;
    }
    assert!(orders(&t.decide_as(&profile, 200, &mut mind)).is_empty());
    assert!(t
        .decide_as(&profile, 600, &mut mind)
        .iter()
        .any(|cmd| matches!(
            cmd,
            GameCommand::AttackMove { entities, target_x, .. }
                if entities.len() == 2 && *target_x == 32.
        )));
}

#[test]
fn wounded_troops_fall_back_and_an_emergency_recalls_the_rest() {
    let mut t = army();
    let mut mind = fresh();
    let p = commander(Strategy::Warmonger);
    let opening = orders(&t.decide_as(&p, 100, &mut mind));
    for u in &mut t.view.units {
        u.x = 24.;
        u.moving = true;
    }
    let hurt = opening[0];
    t.view
        .units
        .iter_mut()
        .find(|u| u.id == hurt)
        .unwrap()
        .health = 30;
    let withdrawn = t.decide_as(&p, 140, &mut mind);
    assert!(withdrawn.iter().any(|cmd| matches!(
        cmd,
        GameCommand::Move { entities, target_x, .. }
            if entities == &[hurt] && target_x.abs() < 10.
    )));
    for _ in 0..3 {
        t.unit(UnitType::Infantry, None);
        t.view.units.last_mut().unwrap().owner = RIVAL;
    }
    let recall = t.decide_as(&p, 160, &mut mind);
    assert!(recall.iter().any(|cmd| matches!(
        cmd,
        GameCommand::Move { entities, target_x, .. }
            if entities.len() == 7 && target_x.abs() < 10.
    )));
    t.view.units.truncate(9);
    for u in &mut t.view.units {
        u.health = 100;
    }
    assert!(
        orders(&t.decide_as(&p, 180, &mut mind)).is_empty(),
        "must regroup"
    );
}

fn islands() -> (Table, (f32, f32), (f32, f32)) {
    let mut t = army();
    t.map = GameMap::generate_for_players(MapKind::Islands, 7, 64, 2);
    let (home, there) = (t.map.starts()[1], t.map.starts()[0]);
    let regions = t.map.land_regions();
    assert_ne!(regions.at(home.0, home.1), regions.at(there.0, there.1));
    for (b, p) in t.view.buildings.iter_mut().zip([home, there]) {
        (b.x, b.z) = p;
    }
    for u in &mut t.view.units {
        (u.x, u.z) = home;
    }
    t.territory = Territory::compute(t.map.half(), &[Claim::new(1, ME, home.0, home.1)]);
    (t, home, there)
}

#[test]
fn defense_checks_each_soldiers_island_even_when_the_first_one_is_away() {
    let (mut t, home, there) = islands();
    t.view.units.truncate(2);
    (t.view.units[0].x, t.view.units[0].z) = there;
    t.unit(UnitType::Infantry, None);
    let intruder = t.view.units.last_mut().unwrap();
    intruder.owner = RIVAL;
    (intruder.x, intruder.z) = home;
    for strategy in [Strategy::Balanced, Strategy::Isolationist] {
        let cmds = t.decide_as(&commander(strategy), 1, &mut fresh());
        assert_eq!(orders(&cmds), vec![t.view.units[1].id]);
    }
}

#[test]
fn escort_stays_offshore_and_an_invasion_waits_for_the_wave_to_land() {
    let (mut t, home, there) = islands();
    let p = commander(Strategy::Merchant);
    let mut mind = fresh();
    assert!(orders(&t.decide_as(&p, 100, &mut mind)).is_empty());
    t.building(BuildingType::Dockyard, home, false);
    let escort = t.unit(UnitType::Warship, None);
    let cmds = t.decide_as(&p, 120, &mut mind);
    let regions = t.map.land_regions();
    assert!(cmds.iter().any(|cmd| matches!(
        cmd,
        GameCommand::AttackMove { entities, target_x, target_z }
            if entities == &[escort] && !t.map.is_land(*target_x, *target_z)
    )));
    assert!(cmds.iter().any(|cmd| matches!(
        cmd,
        GameCommand::Move { entities, target_x, target_z, .. }
            if entities.len() == 8 && regions.at(*target_x, *target_z) == regions.at(there.0, there.1)
    )));
    for u in &mut t.view.units {
        u.moving = true;
    }
    for u in &mut t.view.units[..3] {
        (u.x, u.z) = there;
    }
    assert!(orders(&t.decide_as(&p, 140, &mut mind)).is_empty());
    for u in &mut t.view.units[..7] {
        (u.x, u.z) = there;
    }
    assert!(orders(&t.decide_as(&p, 160, &mut mind)).len() >= 4);
}

#[test]
fn soldiers_guard_together_behind_a_gate_and_stop_marching_once_there() {
    let mut t = army();
    let profile = commander(Strategy::Isolationist);
    t.building(BuildingType::Gate, (15., 0.), false);
    t.building(BuildingType::Farm, (12., 0.), false);
    let cmds = t.decide_as(&profile, 1, &mut fresh());
    let [(entities, x, z)] = cmds
        .iter()
        .filter_map(|c| match c {
            GameCommand::Move {
                entities,
                target_x,
                target_z,
                ..
            } => Some((entities, *target_x, *target_z)),
            _ => None,
        })
        .collect::<Vec<_>>()[..]
    else {
        panic!("one formation at the gate: {cmds:?}")
    };
    assert_eq!(entities.len(), 9);
    assert!(x < 12. && x >= 10. && z == 0.);
    for u in &mut t.view.units {
        (u.x, u.z) = (x, z);
    }
    assert!(t.decide_as(&profile, 30, &mut fresh()).is_empty());
}

#[test]
fn a_working_siege_outlasts_the_march_timeout_but_a_stuck_one_does_not() {
    let mut t = army();
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    t.decide_as(&p, 100, &mut mind);
    // The wing reaches its turning point and rejoins.
    t.decide_as(&p, 120, &mut mind);
    for u in &mut t.view.units {
        u.engaged = true;
    }
    t.view.units[0].in_range = true;
    assert!(t.decide_as(&p, 8000, &mut mind).is_empty());
    t.view.units[0].in_range = false;
    assert!(t
        .decide_as(&p, 8040, &mut mind)
        .iter()
        .any(|c| matches!(c, GameCommand::Move { entities, .. } if entities.len() == 8)));
}

#[test]
fn a_saved_expedition_preserves_the_roster_hash_and_next_orders() {
    let t = army();
    let p = commander(Strategy::Warmonger);
    let mut ai = AiPlayers::default();
    ai.add(ME, AiDifficulty::Hard, 1);
    let original = ai.controllers.get_mut(&ME.0).unwrap();
    let mut mind = original.mind.clone();
    t.decide_as(&p, 100, &mut mind);
    // Isolate the campaign from any dice consumed during the decision.
    let prior = ai.fingerprint().next().unwrap();
    ai.controllers.get_mut(&ME.0).unwrap().mind.campaign = mind.campaign;
    assert_ne!(ai.fingerprint().next().unwrap(), prior);
    let serialized = ron::to_string(&ai.saved()).unwrap();
    let saved: Vec<SavedOpponent> = ron::from_str(&serialized).unwrap();
    let mut restored = AiPlayers::default();
    restored.add(ME, AiDifficulty::Hard, 1);
    assert!(restored.restore(&saved));
    assert!(ai.fingerprint().eq(restored.fingerprint()));
    let next = |players: &mut AiPlayers| {
        t.decide_as(
            &p,
            120,
            &mut players.controllers.get_mut(&ME.0).unwrap().mind,
        )
    };
    let expected = next(&mut ai);
    assert!(!expected.is_empty());
    assert_eq!(
        ron::to_string(&expected).unwrap(),
        ron::to_string(&next(&mut restored)).unwrap()
    );
    let legacy: SavedOpponent =
        ron::from_str("(player:2,next_sequence:4,next_think:200,dice:7,rest_until:64)").unwrap();
    assert_eq!(legacy.campaign, Campaign::default());
}

#[test]
fn the_same_half_strength_army_funds_different_openings() {
    let (mut t, ..) = garrisoned(AiDifficulty::Hard);
    t.view
        .buildings
        .retain(|b| b.building_type != BuildingType::Stable);
    past_the_first_age(&mut t);
    t.state
        .researched_techs
        .extend(["military_1".into(), "civic_1".into()]);
    t.state.storage = ResourceBundle::splat(500);
    t.resources(500, 500, 500);
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    for _ in 0..hard.soldiers / 2 {
        t.unit(UnitType::Infantry, None);
    }
    t.state.population_cap = 30;
    for (style, kind) in [
        (Strategy::Warmonger, BuildingType::Stable),
        (Strategy::Isolationist, BuildingType::Temple),
        (Strategy::Expansionist, BuildingType::TownCenter),
    ] {
        let commands = t.decide_as(&hard.specialize(style), 1, &mut fresh());
        assert_eq!(laid(&t, &commands), vec![kind], "{style:?} {commands:?}");
    }
    second_city(&mut t, (20., 0.));
    let merchant = hard.specialize(Strategy::Merchant);
    assert_eq!(
        laid(&t, &t.decide_as(&merchant, 1, &mut fresh())),
        vec![BuildingType::Market]
    );
}
