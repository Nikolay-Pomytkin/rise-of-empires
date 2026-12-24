//! Exercise the opponent through the same decision boundary as a match.
use super::super::tactics::PATIENCE;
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

/// Nine soldiers, seven of them on foot, and a rival's city.
fn nine() -> Table {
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

/// The same, but the last of those on foot is hurt: he stays at home when the
/// other eight set out.
fn army() -> Table {
    let mut t = nine();
    t.view.units[6].health = 74;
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

/// One more soldier at the city does more than one left at home.
#[test]
fn everyone_fit_goes_and_only_an_isolationist_leaves_a_guard() {
    for (strategy, more, stay) in [
        (Strategy::Warmonger, 0, 0),
        (Strategy::Merchant, 0, 0),
        (Strategy::Merchant, 16, 0),
        (Strategy::Expansionist, 16, 0),
        (Strategy::Isolationist, 0, 2),
        (Strategy::Isolationist, 16, 6),
    ] {
        let mut t = army();
        soldiers(&mut t, ME, more, (0., 4.));
        let mut mind = fresh();
        t.decide_as(&commander(strategy), 100, &mut mind);
        let saved = ron::to_string(&mind.campaign).unwrap();
        let went = |u: &&UnitView| saved.contains(&format!("({})", u.id.0));
        let wave: Vec<_> = t.view.units.iter().filter(went).collect();
        assert_eq!(wave.len(), 8 + more - stay, "{strategy:?} with {more} more");
        assert!(wave.iter().all(|u| u.health == 100), "{strategy:?}");
    }
}

#[test]
fn horsemen_flank_and_replacements_wait_at_home() {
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
fn guards_follow_nobody_home() {
    // One of its soldiers, `x` tiles from its town, is after a horseman at
    // `foe`.
    let turns_back = |x: f32, foe: Option<f32>, at_blows: bool, profile: &AiProfile| {
        let mut t = army();
        t.view.buildings.last_mut().unwrap().x = 60.;
        let target = foe.map(|foe| {
            let id = t.unit(UnitType::Cavalry, None);
            let u = t.view.units.last_mut().unwrap();
            (u.owner, u.x) = (RIVAL, foe);
            id
        });
        let u = &mut t.view.units[0];
        (u.x, u.engaged, u.moving, u.in_range) = (x, true, true, at_blows);
        u.target = target;
        let id = u.id;
        let orders = t.decide_as(profile, 1, &mut fresh());
        let back = |order: &GameCommand| match order {
            GameCommand::Move {
                entities, target_x, ..
            } => entities.contains(&id) && target_x.abs() < 14.,
            _ => false,
        };
        orders.iter().any(back)
    };
    // Its land ends 22 tiles out.
    let hard = commander(Strategy::Expansionist);
    let after = |x: f32| turns_back(x, Some(x + 6.), false, &hard);
    assert_eq!([18., 29., 31.].map(after), [false, false, true]);
    // Whoever is at blows fights on, and whoever is on the way to somebody
    // on its land goes on, also one who hasn't met him yet.
    assert!(!turns_back(31., Some(32.), true, &hard));
    assert!(!turns_back(40., Some(18.), false, &hard));
    assert!(!turns_back(40., None, false, &hard));
    // One that never sets out calls back everyone who is that far off, and
    // Easy lets them run.
    let peaceful = AiProfile::for_difficulty(AiDifficulty::Peaceful);
    let far = |x: f32| turns_back(x, None, true, &peaceful);
    assert_eq!([29., 31.].map(far), [false, true]);
    let easy = AiProfile::for_difficulty(AiDifficulty::Easy);
    assert!(!turns_back(31., Some(37.), false, &easy));
}

#[test]
fn guards_wait_for_raiders_at_the_border() {
    // A rival's horseman was seen `ago` ticks ago, `x` tiles east of its
    // town. Where do its guards, who stand there, go?
    let wait_at = |x: f32, ago: u64, profile: &AiProfile, change: &dyn Fn(&mut Table)| {
        let mut t = nine();
        t.view.buildings.last_mut().unwrap().x = -60.;
        t.unit(UnitType::Cavalry, None);
        let mut raider = t.view.units.pop().unwrap();
        (raider.owner, raider.x, raider.z) = (RIVAL, x, 0.);
        t.view.remembered = vec![Sighting::of(&raider, 5_000 - ago)];
        change(&mut t);
        let mut waits = vec![];
        for order in t.decide_as(profile, 5_000, &mut fresh()) {
            match order {
                GameCommand::Move {
                    entities,
                    target_x,
                    target_z,
                    ..
                } if target_x > 10. => waits.push((entities.len(), target_x, target_z)),
                _ => {}
            }
        }
        waits
    };
    let stays = |strategy| AiProfile {
        first_attack: 90_000,
        ..commander(strategy)
    };
    let hard = stays(Strategy::Expansionist);
    let nothing = |_: &mut Table| {};
    // All nine of them, just inside the border, which is 22 tiles out.
    assert_eq!(wait_at(35., 100, &hard, &nothing), vec![(9, 18., 0.)]);
    // Not when they have been gone for long, are far off, or are at home
    // there themselves.
    assert_eq!(wait_at(35., 500, &hard, &nothing), vec![]);
    assert_eq!(wait_at(59., 100, &hard, &nothing), vec![]);
    let theirs = |t: &mut Table| {
        let claims = [(1, ME, 0.), (2, RIVAL, 40.)].map(|(id, who, x)| Claim::new(id, who, x, 0.));
        t.territory = Territory::compute(t.map.half(), &claims);
    };
    assert_eq!(wait_at(35., 100, &hard, &theirs), vec![]);
    // The wounded go home, and so do Easy's.
    let wounded = |t: &mut Table| t.view.units.iter_mut().for_each(|u| u.health = 60);
    assert_eq!(wait_at(35., 100, &hard, &wounded), vec![]);
    assert_eq!(
        wait_at(35., 100, &stays(Strategy::Balanced), &nothing),
        vec![]
    );
}

#[test]
fn an_emergency_recalls_a_wave_that_is_not_about_to_win() {
    let mut t = army();
    let mut mind = fresh();
    let p = commander(Strategy::Warmonger);
    t.decide_as(&p, 100, &mut mind);
    for u in &mut t.view.units {
        u.x = 24.;
        u.moving = true;
    }
    t.decide_as(&p, 140, &mut mind);
    // Three enemies at its own gates, where one soldier stayed. With nobody
    // at theirs it takes their city first...
    for _ in 0..3 {
        t.unit(UnitType::Infantry, None);
        t.view.units.last_mut().unwrap().owner = RIVAL;
    }
    let recalls = |cmds: &[GameCommand]| {
        cmds.iter().any(|cmd| match cmd {
            GameCommand::Move { entities, .. } => entities.len() == 8,
            _ => false,
        })
    };
    let pressing = t.decide_as(&p, 150, &mut mind.clone());
    assert!(!recalls(&pressing), "{pressing:?}");
    // ...but not with five of them in the way there.
    for _ in 0..5 {
        t.unit(UnitType::Infantry, None);
        let foe = t.view.units.last_mut().unwrap();
        (foe.owner, foe.x) = (RIVAL, 28.);
    }
    let recall = t.decide_as(&p, 160, &mut mind);
    assert!(recall.iter().any(|cmd| matches!(
        cmd,
        GameCommand::Move { entities, target_x, .. }
            if entities.len() == 8 && target_x.abs() < 10.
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
    let over = |cmds: &[GameCommand]| -> Vec<EntityId> {
        let sent = cmds.iter().filter_map(|cmd| match cmd {
            GameCommand::Move {
                entities,
                target_x,
                target_z,
                ..
            } if regions.at(*target_x, *target_z) == regions.at(there.0, there.1) => {
                Some(entities.clone())
            }
            _ => None,
        });
        sent.flatten().collect()
    };
    // Six on foot set out, and the two horsemen after them, in time to land
    // with them.
    let riders: Vec<_> = t.view.units[7..9].iter().map(|u| u.id).collect();
    let afoot = over(&cmds);
    assert_eq!(afoot.len(), 6);
    assert!(afoot.iter().all(|id| !riders.contains(id)));
    for u in t.view.units.iter_mut().filter(|u| afoot.contains(&u.id)) {
        u.moving = true;
    }
    assert!(over(&t.decide_as(&p, 140, &mut mind)).is_empty());
    let far = shared::distance(home.0, home.1, there.0, there.1);
    let later = 120 + (far * 0.14) as u64 * 20;
    assert_eq!(over(&t.decide_as(&p, later, &mut mind)), riders);
    for u in &mut t.view.units {
        u.moving = true;
    }
    for u in &mut t.view.units[..3] {
        (u.x, u.z) = there;
    }
    assert!(orders(&t.decide_as(&p, later + 20, &mut mind)).is_empty());
    for u in &mut t.view.units[..7] {
        (u.x, u.z) = there;
    }
    assert!(orders(&t.decide_as(&p, later + 40, &mut mind)).len() >= 4);
}

#[test]
fn soldiers_guard_together_behind_a_gate_and_stop_marching_once_there() {
    let mut t = nine();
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
    // At the walls, all of them under orders to take the city.
    let city = t.view.buildings[1].id;
    for u in &mut t.view.units {
        u.engaged = true;
        u.attacking = Some(city);
    }
    t.view.units[0].in_range = true;
    assert!(t.decide_as(&p, 8000, &mut mind).is_empty());
    // The last three of eight are no siege, though they shoot at it still.
    let mut few = army();
    few.view.units = t.view.units[..3].to_vec();
    let mut worn = mind.clone();
    assert!(few
        .decide_as(&p, 8020, &mut worn)
        .iter()
        .any(|c| matches!(c, GameCommand::Move { entities, .. } if entities.len() == 3)));
    // Nor is one that has had twice the time and still hasn't taken it.
    assert!(t
        .decide_as(&p, 100 + 12 * 60 * 20, &mut mind.clone())
        .iter()
        .any(|c| matches!(c, GameCommand::Move { entities, .. } if entities.len() == 8)));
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
    // Isolate what it carries from any dice consumed during the decision:
    // each part of it counts in the hash.
    let prior = ai.fingerprint().next().unwrap();
    ai.controllers.get_mut(&ME.0).unwrap().mind.campaign = mind.campaign;
    let mut hashes = vec![prior, ai.fingerprint().next().unwrap()];
    let carried = &mut ai.controllers.get_mut(&ME.0).unwrap().mind;
    carried.saving.food = 500;
    hashes.push(ai.fingerprint().next().unwrap());
    let carried = &mut ai.controllers.get_mut(&ME.0).unwrap().mind;
    carried.ordered = vec![(BuildingType::Temple, 1)];
    hashes.push(ai.fingerprint().next().unwrap());
    let carried = &mut ai.controllers.get_mut(&ME.0).unwrap().mind;
    carried.given_up = vec![GivenUp {
        building: BuildingType::TownCenter,
        town: None,
        until: 900,
    }];
    hashes.push(ai.fingerprint().next().unwrap());
    hashes.dedup();
    assert_eq!(hashes.len(), 5);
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
    assert!(legacy.ordered.is_empty() && legacy.given_up.is_empty());
    // An expedition saved before waves took engines along.
    let old_wave = "(retry_at:0,sortie:Some((city:(3),enemy:(1),started:100,main:[(4)],wing:[],phase:Assault)))";
    assert!(ron::from_str::<Campaign>(old_wave).is_ok());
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

/// Two engines beside the army, and a rival's city as far off as `x`.
fn siege_train(x: f32) -> (Table, Vec<EntityId>, EntityId) {
    let mut t = army();
    t.map = GameMap::generate(MapKind::Open, 1, 256);
    let half = t.map.half();
    t.territory = Territory::compute(
        half,
        &[Claim::new(1, ME, 0., 0.), Claim::new(2, RIVAL, x, 0.)],
    );
    t.view.buildings[1].x = x;
    let city = t.view.buildings[1].id;
    let engines = [UnitType::Catapult, UnitType::Trebuchet].map(|kind| t.unit(kind, None));
    (t, engines.to_vec(), city)
}

/// Whom `commands` send to strike at `target`, order by order.
fn strikes(commands: &[GameCommand], target: EntityId) -> Vec<Vec<EntityId>> {
    let strikes = commands.iter().filter_map(|command| match command {
        GameCommand::Attack {
            entities,
            target: t,
        } if *t == target => Some(entities.clone()),
        _ => None,
    });
    strikes.collect()
}

fn put(t: &mut Table, who: &[EntityId], x: f32, moving: bool) {
    for u in t.view.units.iter_mut().filter(|u| who.contains(&u.id)) {
        (u.x, u.z, u.moving, u.engaged) = (x, 0., moving, moving);
    }
}

#[test]
fn engines_strike_the_city_itself_from_behind_the_troops() {
    // A city close by: straight to the assault, troops first.
    let (t, engines, city) = siege_train(32.);
    let p = commander(Strategy::Warmonger);
    let cmds = t.decide_as(&p, 100, &mut fresh());
    let last = cmds
        .iter()
        .rposition(|c| matches!(c, GameCommand::AttackMove { .. }));
    let siege = cmds.iter().position(|c| {
        matches!(c, GameCommand::Attack { entities, target } if *target == city && *entities == engines)
    });
    assert!(siege.unwrap() > last.unwrap(), "{cmds:?}");
    // They are no part of the wave, nor of the guard left at home.
    assert!(cmds.iter().all(|c| match c {
        GameCommand::AttackMove { entities, .. } => entities.iter().all(|id| !engines.contains(id)),
        _ => true,
    }));

    // At home, with nobody to attack yet, they wait out of the way.
    let waiting = t.decide_as(&p, 1, &mut fresh());
    assert!(strikes(&waiting, city).is_empty());
    let sent = |id: &EntityId| {
        waiting
            .iter()
            .any(|c| matches!(c, GameCommand::Move { entities, .. } if entities.contains(id)))
    };
    assert!(engines.iter().all(sent), "{waiting:?}");
}

#[test]
fn whoever_is_nearly_there_waits_for_the_rest_outside_the_enemys_land() {
    let (mut t, engines, city) = siege_train(120.);
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    let set_out = t.decide_as(&p, 100, &mut mind);
    let wave = orders(&set_out);
    assert_eq!(wave.len(), 8);
    // The engines go with them, not stopping for anything on the way.
    assert!(set_out.iter().any(|c| matches!(
        c,
        GameCommand::Move { entities, target_x, .. } if *entities == engines && *target_x == 120.
    )));

    // Two horsemen arrive first and halt; the others march on.
    put(&mut t, &wave, 60., true);
    put(&mut t, &engines, 40., true);
    put(&mut t, &wave[..2], 92., true);
    let halts = |cmds: &[GameCommand]| -> Vec<EntityId> {
        cmds.iter()
            .filter_map(|c| match c {
                GameCommand::Stop { entities } => Some(entities.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    let cmds = t.decide_as(&p, 600, &mut mind);
    assert_eq!(halts(&cmds), wave[..2]);
    let owner = t.territory.owner_at(92., 0.);
    assert_ne!(owner, Some(RIVAL), "outside its land");
    put(&mut t, &wave[..2], 92., false);
    let cmds = t.decide_as(&p, 640, &mut mind);
    assert!(halts(&cmds).is_empty() && orders(&cmds).is_empty());

    // The troops are there, and still wait for their engines.
    put(&mut t, &wave, 92., false);
    assert!(orders(&t.decide_as(&p, 1200, &mut mind)).is_empty());
    // With those up too, the assault.
    put(&mut t, &engines, 93., true);
    let cmds = t.decide_as(&p, 1600, &mut mind);
    assert_eq!(strikes(&cmds, city), vec![engines.clone()]);
    assert!(orders(&cmds).len() >= 6, "{cmds:?}");
}

#[test]
fn a_wave_that_never_gets_together_goes_if_it_is_enough_and_home_if_not() {
    let p = commander(Strategy::Warmonger);
    let outcome = |came: usize, defenders: usize| {
        let (mut t, _, city) = siege_train(120.);
        t.view.units.truncate(9);
        let mut mind = fresh();
        let wave = orders(&t.decide_as(&p, 100, &mut mind));
        put(&mut t, &wave, 40., false);
        put(&mut t, &wave[..came], 92., false);
        for _ in 0..defenders {
            let id = t.unit(UnitType::Infantry, None);
            t.view.units.last_mut().unwrap().owner = RIVAL;
            put(&mut t, &[id], 118., false);
        }
        // Long past what the slowest need.
        let cmds = t.decide_as(&p, 4000, &mut mind);
        let goes = cmds.iter().any(|c| match c {
            GameCommand::AttackMove { target_x, .. } => *target_x == 120.,
            GameCommand::Attack { target, .. } => *target == city,
            _ => false,
        });
        (goes, mind.campaign != Campaign::default())
    };
    // Half of them is enough to go on with, and three for an empty city...
    assert_eq!(outcome(4, 6), (true, true));
    assert_eq!(outcome(3, 0), (true, true));
    // ...but not three against six.
    assert_eq!(outcome(3, 6).0, false);
}

#[test]
fn infantry_turn_on_the_city_once_it_is_open_and_back_when_pressed() {
    let mut t = army();
    let city = t.view.buildings[1].id;
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    let wave = orders(&t.decide_as(&p, 100, &mut mind));
    // At the city, the flanking horsemen with them.
    put(&mut t, &wave, 26., true);
    t.decide_as(&p, 120, &mut mind);
    for u in &mut t.view.units[7..9] {
        (u.x, u.moving, u.engaged) = (26., false, false);
    }
    t.decide_as(&p, 140, &mut mind);
    for u in &mut t.view.units[7..9] {
        u.engaged = true;
    }
    // Eight defenders: everyone fights them.
    let mut foes = vec![];
    for _ in 0..8 {
        foes.push(t.unit(UnitType::Infantry, None));
        t.view.units.last_mut().unwrap().owner = RIVAL;
    }
    put(&mut t, &foes, 28., true);
    assert!(strikes(&t.decide_as(&p, 160, &mut mind), city).is_empty());
    // Two left: three fight each, the horsemen first of all, and the rest
    // go for the town center.
    t.view.units.retain(|u| !foes[2..].contains(&u.id));
    let cmds = t.decide_as(&p, 180, &mut mind);
    let at_the_city = strikes(&cmds, city).concat();
    let infantry: Vec<_> = wave
        .iter()
        .copied()
        .filter(|id| t.view.units[..7].iter().any(|u| u.id == *id))
        .collect();
    assert_eq!(at_the_city, infantry[4..]);
    // Already at it, they need no second order.
    for cmd in &cmds {
        if let GameCommand::Attack { entities, target } = cmd {
            let told = |u: &&mut UnitView| entities.contains(&u.id);
            for u in t.view.units.iter_mut().filter(told) {
                (u.attacking, u.target) = (Some(*target), Some(*target));
            }
        }
    }
    assert!(orders(&t.decide_as(&p, 200, &mut mind)).is_empty());
    // Outnumbered there, they turn round and fight.
    for _ in 0..8 {
        let id = t.unit(UnitType::Cavalry, None);
        t.view.units.last_mut().unwrap().owner = RIVAL;
        put(&mut t, &[id], 28., true);
    }
    let cmds = t.decide_as(&p, 220, &mut mind);
    assert_eq!(orders(&cmds), at_the_city, "{cmds:?}");
    assert!(strikes(&cmds, city).is_empty());
}

#[test]
fn it_goes_for_a_city_it_outnumbers_and_waits_for_a_better_chance_at_the_others() {
    let mut t = army();
    let p = AiProfile {
        soldiers: 12,
        ..commander(Strategy::Merchant)
    };
    let sets_out =
        |t: &Table, p: &AiProfile, now: u64| !orders(&t.decide_as(p, now, &mut fresh())).is_empty();
    let defenders = |t: &mut Table, count: usize| {
        for _ in 0..count {
            t.unit(UnitType::Infantry, None);
            let u = t.view.units.last_mut().unwrap();
            (u.owner, u.x, u.z) = (RIVAL, 34., 4.);
        }
    };
    // Eight go, one stays. Nobody there, or six: at once.
    assert!(sets_out(&t, &p, 100));
    defenders(&mut t, 6);
    assert!(sets_out(&t, &p, 100));
    // Eight: once it has waited for a better chance.
    defenders(&mut t, 2);
    assert!(!sets_out(&t, &p, 100));
    assert!(!sets_out(&t, &p, 99 + PATIENCE));
    assert!(sets_out(&t, &p, 100 + PATIENCE));
    // A warmonger waits half as long.
    let restless = AiProfile {
        strategy: Strategy::Warmonger,
        ..p
    };
    assert!(sets_out(&t, &restless, 100 + PATIENCE / 2));
    // Sixteen are more than it can beat: an army that only waits is no
    // threat, but it waits twice as long.
    defenders(&mut t, 8);
    assert!(!sets_out(&t, &p, 99 + 2 * PATIENCE));
    assert!(sets_out(&t, &p, 100 + 2 * PATIENCE));
    // With that army away from home, few of whom would be back in time, the
    // city is there for the taking.
    for u in t.view.units.iter_mut().filter(|u| u.owner == RIVAL) {
        u.x = -34.;
    }
    assert!(sets_out(&t, &p, 100));
}

#[test]
fn a_city_just_taken_is_held_until_it_settles() {
    let mut t = army();
    let city = t.view.buildings[1].id;
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    // The wave, those sent round the side with it: all but the one who stays.
    let mut wave = orders(&t.decide_as(&p, 100, &mut mind));
    wave.extend(t.view.units[7..9].iter().map(|u| u.id));
    put(&mut t, &wave, 26., false);
    t.decide_as(&p, 120, &mut mind);
    // Theirs now, and still settling: nobody goes home or on to the next.
    t.view.buildings[1].owner = ME;
    t.view.buildings[1].assimilating = true;
    let half = t.map.half();
    t.territory = Territory::compute(
        half,
        &[Claim::new(1, ME, 0., 0.), Claim::new(2, ME, 32., 0.)],
    );
    let next = t.building(BuildingType::TownCenter, (60., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = RIVAL;
    let toward_the_next = |cmds: &[GameCommand]| {
        cmds.iter().any(|c| match c {
            GameCommand::AttackMove { target_x, .. } | GameCommand::Move { target_x, .. } => {
                *target_x < 20. || *target_x > 45.
            }
            GameCommand::Attack { target, .. } => *target == next,
            _ => false,
        })
    };
    let held = |t: &Table, now: u64, mind: &mut Mind| {
        let cmds = t.decide_as(&p, now, mind);
        let theirs: Vec<_> = cmds
            .into_iter()
            .filter(|c| match c {
                GameCommand::AttackMove { entities, .. }
                | GameCommand::Move { entities, .. }
                | GameCommand::Attack { entities, .. } => {
                    entities.iter().any(|id| wave.contains(id))
                }
                _ => false,
            })
            .collect();
        theirs
    };
    for now in [140, 400, 900, 1300] {
        assert!(!toward_the_next(&held(&t, now, &mut mind)), "at {now}");
    }
    // Its old owner's soldiers come back for it: everyone there meets them.
    let foe = t.unit(UnitType::Infantry, None);
    t.view.units.last_mut().unwrap().owner = RIVAL;
    put(&mut t, &[foe], 40., true);
    let mut met = orders(&held(&t, 1320, &mut mind));
    met.sort_unstable();
    let mut everyone = wave.clone();
    everyone.sort_unstable();
    assert_eq!(met, everyone);
    // Settled: the expedition is over.
    t.view.units.pop();
    t.view
        .buildings
        .iter_mut()
        .find(|b| b.id == city)
        .unwrap()
        .assimilating = false;
    t.decide_as(&p, 1340, &mut mind);
    let over = mind.campaign.clone();
    t.decide_as(&p, 1360, &mut mind);
    assert_eq!(mind.campaign, over, "it rests before the next");
}

#[test]
fn its_capital_lost_every_soldier_goes_to_take_it_back() {
    let mut t = army();
    let (capital, theirs) = (t.view.buildings[0].id, t.view.buildings[1].id);
    let second = t.building(BuildingType::TownCenter, (-20., 0.), false);
    t.view.capitals = BTreeMap::from([(ME, capital), (RIVAL, theirs)]);
    t.view.buildings[0].owner = RIVAL;
    let everyone: Vec<_> = t.view.units.iter().map(|u| u.id).collect();
    let p = commander(Strategy::Isolationist);
    // Long before it may attack anyone: this is defence.
    let back = strikes(&t.decide_as(&p, 1, &mut fresh()), capital);
    assert_eq!(back, vec![everyone.clone()]);
    // With no other city left, too.
    t.view.buildings.retain(|b| b.id != second);
    let back = strikes(&t.decide_as(&p, 1, &mut fresh()), capital);
    assert_eq!(back, vec![everyone]);
    // Where it takes every city to put it out, only then.
    t.victory = VictoryCondition::Conquest;
    assert_eq!(strikes(&t.decide_as(&p, 1, &mut fresh()), capital).len(), 1);
    t.building(BuildingType::TownCenter, (-20., 0.), false);
    assert!(strikes(&t.decide_as(&p, 1, &mut fresh()), capital).is_empty());
    // Easy and the tutorial's rival make no such sally.
    t.victory = VictoryCondition::Capital;
    let easy = AiProfile::for_difficulty(AiDifficulty::Easy);
    assert!(strikes(&t.decide_as(&easy, 1, &mut fresh()), capital).is_empty());
}

/// `count` soldiers of `owner`'s at (`x`, `z`).
fn soldiers(t: &mut Table, owner: PlayerId, count: usize, (x, z): (f32, f32)) {
    for _ in 0..count {
        t.unit(UnitType::Infantry, None);
        let u = t.view.units.last_mut().unwrap();
        (u.owner, u.x, u.z) = (owner, x, z);
    }
}

fn sets_out(t: &Table, p: &AiProfile) -> bool {
    !orders(&t.decide_as(p, 100, &mut fresh())).is_empty()
}

#[test]
fn an_army_it_can_replace_waits_for_no_better_chance() {
    // More of them in the city than it could beat.
    let mut t = army();
    in_age(&mut t, "classical_age");
    soldiers(&mut t, RIVAL, 16, (34., 4.));
    let p = commander(Strategy::Merchant);
    assert!(!sets_out(&t, &p));
    // With the price of another army in store, whoever breaks first loses.
    t.state.resources = ResourceBundle::splat(3000);
    assert!(sets_out(&t, &p));
    // Its first age is no time for that.
    in_age(&mut t, "ancient_age");
    assert!(!sets_out(&t, &p));
}

#[test]
fn a_wave_is_half_the_army_its_age_calls_for() {
    let mut t = army();
    let p = commander(Strategy::Merchant);
    assert!(sets_out(&t, &p));
    // Nine soldiers are no wave of an army of thirty.
    in_age(&mut t, "gunpowder_age");
    t.state.population_cap = 85;
    assert!(!sets_out(&t, &p));
    soldiers(&mut t, ME, 9, (0., 4.));
    assert!(sets_out(&t, &p));
}

#[test]
fn a_few_intruders_do_not_keep_its_whole_army_at_home() {
    let p = commander(Strategy::Warmonger);
    let marches = |intruders: usize| {
        let mut t = army();
        soldiers(&mut t, RIVAL, intruders, (4., 8.));
        let commands = t.decide_as(&p, 100, &mut fresh());
        commands.iter().any(|c| {
            matches!(c, GameCommand::AttackMove { entities, target_x, .. }
                if *target_x == 32. && entities.len() >= 5)
        })
    };
    assert!(marches(0) && marches(1));
    assert!(!marches(3));
}

/// `t` with the soldiers in it from the `from`th on out of sight, but
/// remembered. `there`: for all it knows they still are where they were.
fn out_of_sight(t: &mut Table, from: usize, there: bool) {
    let last = |u: &UnitView| {
        let mut last = Sighting::of(u, 0);
        last.there = there;
        last
    };
    t.view.remembered = t.view.units.split_off(from).iter().map(last).collect();
}

#[test]
fn it_stays_home_while_an_army_as_large_could_be_there_first() {
    let p = commander(Strategy::Warmonger);
    // Eight of its nine are fit to go, 32 tiles to the city.
    let goes = |count: usize, at: (f32, f32)| {
        let mut t = army();
        soldiers(&mut t, RIVAL, count, at);
        sets_out(&t, &p)
    };
    // Off its own land and off theirs: nobody it would have to fight now.
    assert!(!goes(7, (0., 31.)));
    // Too few to be a danger, or further away than it has to go itself.
    assert!(goes(6, (0., 31.)));
    assert!(goes(7, (0., 33.)));
    // After its first three ages it takes the risk.
    let goes_in = |age: &str| {
        let mut t = army();
        in_age(&mut t, age);
        soldiers(&mut t, RIVAL, 7, (0., 31.));
        sets_out(&t, &p)
    };
    assert!(!goes_in("medieval_age") && goes_in("gunpowder_age"));
    // Those of two rivals don't come together.
    let mut t = army();
    soldiers(&mut t, RIVAL, 4, (0., 31.));
    soldiers(&mut t, PlayerId(3), 4, (0., -31.));
    assert!(sets_out(&t, &p));
    // Nor do warships come, or whoever guards their own land.
    let mut t = army();
    soldiers(&mut t, RIVAL, 7, (0., 31.));
    for u in &mut t.view.units[9..] {
        u.unit_type = UnitType::Warship;
    }
    assert!(sets_out(&t, &p));
    let mut t = army();
    soldiers(&mut t, RIVAL, 7, (0., 31.));
    let claims =
        [(ME, 0.), (RIVAL, 45.)].map(|(owner, z)| Claim::new(owner.0.into(), owner, 0., z));
    t.territory = Territory::compute(t.map.half(), &claims);
    assert_eq!(t.territory.owner(0, 31), Some(RIVAL));
    assert!(sets_out(&t, &p));
}

#[test]
fn an_army_that_has_left_its_city_may_be_anywhere() {
    let p = commander(Strategy::Warmonger);
    // An army it can replace waits for no better chance at the city that
    // these eight hold...
    let goes = |last_seen: Option<bool>| {
        let mut t = army();
        in_age(&mut t, "classical_age");
        t.state.resources = ResourceBundle::splat(3000);
        soldiers(&mut t, RIVAL, 8, (34., 4.));
        if let Some(there) = last_seen {
            out_of_sight(&mut t, 9, there);
        }
        sets_out(&t, &p)
    };
    assert!(goes(None) && goes(Some(true)));
    // ...but it does until it knows where they went.
    assert!(!goes(Some(false)));
}

#[test]
fn a_wave_turns_back_when_an_army_as_large_may_be_at_its_gates_before_it() {
    let p = commander(Strategy::Warmonger);
    // Whether the eight who set out turn back when they are at `x` and
    // `count` soldiers have left the place it last saw them at, with
    // `guards` more of its own at home.
    let turns = |x: f32, count: usize, guards: usize| {
        let mut t = army();
        let mut mind = fresh();
        assert_eq!(orders(&t.decide_as(&p, 100, &mut mind)).len(), 6);
        let wave: Vec<_> = t.view.units.iter().map(|u| u.id).collect();
        let wave = [&wave[..6], &wave[7..]].concat();
        put(&mut t, &wave, x, true);
        soldiers(&mut t, ME, guards, (0., 4.));
        let known = t.view.units.len();
        soldiers(&mut t, RIVAL, count, (-40., 0.));
        out_of_sight(&mut t, known, false);
        let commands = t.decide_as(&p, 140, &mut mind);
        commands.iter().any(|c| {
            matches!(c, GameCommand::Move { entities, target_x, .. }
                if entities.len() == 8 && target_x.abs() < 10.)
        })
    };
    assert!(turns(12., 7, 0));
    // Not for a few of them, nor with as many at home already, nor when it is
    // nearer to their city than to its own.
    assert!(!turns(12., 6, 0));
    assert!(turns(12., 7, 5) && !turns(12., 7, 6));
    assert!(!turns(20., 7, 0));
}

#[test]
fn a_wave_with_the_enemy_at_its_heels_fights_its_way_home() {
    let mut t = army();
    t.view.buildings[1].x = 60.;
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    t.decide_as(&p, 100, &mut mind);
    let wave: Vec<_> = t.view.units.iter().map(|u| u.id).collect();
    let wave = [&wave[..6], &wave[7..]].concat();
    put(&mut t, &wave, 26., true);
    // They pass it on the way to its city, within reach.
    soldiers(&mut t, RIVAL, 8, (26., 6.));
    let commands = t.decide_as(&p, 140, &mut mind);
    let home = |c: &GameCommand| {
        matches!(c, GameCommand::AttackMove { entities, target_x, target_z }
            if entities.len() == 8 && (*target_x, *target_z) == (0., 0.))
    };
    assert!(commands.iter().any(home), "{commands:?}");
}

#[test]
fn it_goes_for_a_capital_and_for_a_city_few_defend_before_the_nearest() {
    let mut t = army();
    let near = t.view.buildings[1].id;
    let other = PlayerId(3);
    let far = t.building(BuildingType::TownCenter, (-38., 0.), false);
    t.view.buildings.last_mut().unwrap().owner = other;
    let p = commander(Strategy::Warmonger);
    let goes_for = |t: &Table| {
        let mut mind = fresh();
        t.decide_as(&p, 100, &mut mind);
        let saved = ron::to_string(&mind.campaign).unwrap();
        [near, far]
            .into_iter()
            .find(|city| saved.contains(&format!("city:({})", city.0)))
    };
    // The nearest, where every city counts the same...
    t.victory = VictoryCondition::Conquest;
    t.view.capitals = BTreeMap::from([(other, far)]);
    assert_eq!(goes_for(&t), Some(near));
    // ...but a capital that puts its owner out of the match first.
    t.victory = VictoryCondition::Capital;
    assert_eq!(goes_for(&t), Some(far));
    // One nobody holds before one that is held.
    t.victory = VictoryCondition::Conquest;
    soldiers(&mut t, RIVAL, 4, (34., 4.));
    assert_eq!(goes_for(&t), Some(far));
}

#[test]
fn horsemen_come_in_once_those_on_foot_are_at_grips_with_the_city() {
    let (mut t, engines, _) = siege_train(120.);
    let p = commander(Strategy::Warmonger);
    let mut mind = fresh();
    let wave = orders(&t.decide_as(&p, 100, &mut mind));
    let riders: Vec<_> = t.view.units[7..9].iter().map(|u| u.id).collect();
    let sent = |commands: &[GameCommand], who: &[EntityId]| {
        commands.iter().any(|c| match c {
            GameCommand::AttackMove { entities, .. }
            | GameCommand::Move { entities, .. }
            | GameCommand::Attack { entities, .. } => entities.iter().any(|id| who.contains(id)),
            _ => false,
        })
    };
    // Everyone has got together: those on foot go first.
    put(&mut t, &wave, 92., false);
    put(&mut t, &engines, 92., false);
    let assault = t.decide_as(&p, 1600, &mut mind);
    let afoot: Vec<_> = wave
        .iter()
        .copied()
        .filter(|id| !riders.contains(id))
        .collect();
    assert!(sent(&assault, &afoot) && !sent(&assault, &riders));
    put(&mut t, &afoot, 98., true);
    assert!(!sent(&t.decide_as(&p, 1700, &mut mind), &riders));
    // They have reached it: the horsemen turn in from the side.
    put(&mut t, &afoot, 110., true);
    assert!(sent(&t.decide_as(&p, 1800, &mut mind), &riders));
}

#[test]
fn with_every_rival_over_the_sea_it_has_a_port_in_time_for_its_first_attack() {
    let (mut t, home, _) = islands();
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    // A guard, the citizens of its opening and room for nobody else.
    t.view.units.truncate(hard.soldiers.div_ceil(3) as usize);
    t.state.population = t.view.units.len() as u32;
    let beside = |t: &Table, dx: f32, dz: f32| {
        let (x, z) = (home.0 + dx, home.1 + dz);
        t.map.nearest_land(x, z, 6).unwrap()
    };
    let (barracks, farm) = (beside(&t, 7., 0.), beside(&t, -7., 0.));
    t.building(BuildingType::Barracks, barracks, false);
    let farm = t.building(BuildingType::Farm, farm, false);
    for slot in 0..hard.citizens {
        t.worker(farm, slot);
    }
    t.state.population_cap = t.state.population;
    t.resources(500, 500, 500);
    let lays = |now: u64| laid(&t, &t.decide_as(&hard, now, &mut fresh()));
    let port = vec![BuildingType::Dockyard];
    // Its scouts cross first, and have someone to find.
    assert_ne!(lays(hard.first_attack - 5 * 60 * 20 - 1), port);
    assert_eq!(lays(hard.first_attack - 5 * 60 * 20), port);
}
