//! Empires and leaders: who leads what, and the bonuses they give.

use super::combat::{at, entity, no_mans_land, order, RIVAL};
use super::economy::{rich_runtime, step, ME};
use super::spawn_unit_at;
use crate::data::{load_empire_data, parse_empires, rulers_of, standing_effect};
use crate::*;
use shared::*;

fn ruler(empire: &str, leader: &str) -> Ruler {
    Ruler {
        empire: EmpireId::new(empire),
        leader: LeaderId::new(leader),
    }
}

/// Make `player` lead `ruler`, as a match started with that choice would.
fn lead(runtime: &mut SimRuntime, player: PlayerId, ruler: Ruler) {
    runtime
        .sim_world_mut()
        .get_player_mut(player)
        .expect("a player")
        .ruler = Some(ruler);
    // The next tick's modifiers count it.
    step(runtime, 1);
}

fn modifiers(runtime: &mut SimRuntime, player: PlayerId) -> Modifiers {
    runtime
        .world_mut()
        .resource::<crate::data::PlayerModifiers>()
        .get(player)
}

#[test]
fn every_empire_and_leader_gives_bonuses_that_last_the_match() {
    let data = load_empire_data();
    for empire in data.empires.values() {
        assert!(!empire.effects.is_empty(), "{} gives nothing", empire.id);
        assert!(
            empire.starting_resources.total() > 0,
            "{} starts with nothing extra",
            empire.id
        );
        assert_eq!(
            empire.starting_resources.gold, 0,
            "{} starts with gold, which buys next to nothing in the first age",
            empire.id
        );
        for leader in &empire.leaders {
            assert!(!leader.effects.is_empty(), "{} gives nothing", leader.id);
            for effect in leader.effects.iter().chain(&empire.effects) {
                assert!(standing_effect(effect), "{effect:?}");
                assert!(effect.describe().is_some(), "{effect:?} has no line");
            }
        }
    }
}

#[test]
fn an_empire_may_not_give_what_happens_once() {
    let empire = |effects: &str, leader: &str| {
        format!(
            "(id: EmpireId(\"e\"), name: \"E\", description: \"\", theme: \"\", \
             culture: European, effects: [{effects}], \
             leaders: [(id: LeaderId(\"{leader}\"), name: \"L\", title: \"\", description: \"\")])"
        )
    };
    let fine = empire("StorageBonus(amount: 100)", "a");
    assert!(parse_empires(&[("e", &fine)]).is_ok());
    for once in [
        "PopulationCapBonus(amount: 5)",
        "UnitUpgrade(unit: Infantry, tier: 2)",
        "FreeUnit(unit: Citizen, every_seconds: 60)",
        "RevealMap",
    ] {
        let text = empire(once, "a");
        assert!(parse_empires(&[("e", &text)]).is_err(), "{once}");
    }
    // Two empires with one leader between them.
    let other = fine.replace("EmpireId(\"e\")", "EmpireId(\"f\")");
    assert!(parse_empires(&[("e", &fine), ("f", &other)]).is_err());
}

#[test]
fn humans_lead_what_they_chose_and_computers_are_dealt_the_rest() {
    let data = load_empire_data();
    let all: Vec<EmpireId> = data
        .all_empires()
        .iter()
        .map(|empire| empire.id.clone())
        .collect();
    let setup = SkirmishSetup {
        ai_opponents: 3,
        extra_humans: 1,
        rulers: vec![
            Some(ruler("romans", "augustus")),
            // Not a leader of the Greeks: leads nothing.
            Some(ruler("greeks", "augustus")),
        ],
        ..SkirmishSetup::default()
    };
    let rulers = rulers_of(&setup, &data);
    assert_eq!(rulers.len(), 5);
    assert_eq!(rulers[0], Some(ruler("romans", "augustus")));
    assert_eq!(rulers[1], None);
    // The computers take the empires after the Romans, in name order,
    // under their first leaders.
    let romans = all.iter().position(|id| id.0 == "romans").unwrap();
    let after: Vec<&EmpireId> = (1..all.len())
        .map(|offset| &all[(romans + offset) % all.len()])
        .collect();
    for (index, dealt) in rulers[2..].iter().enumerate() {
        let dealt = dealt.as_ref().expect("a computer leads an empire");
        let want = after[index];
        assert_eq!(&dealt.empire, want);
        let first = &data.get_empire(want).unwrap().leaders[0].id;
        assert_eq!(&dealt.leader, first);
    }

    // More computers than empires left: they come round again under the
    // second leader, and no computer leads the human's empire.
    let crowd = SkirmishSetup {
        ai_opponents: 7,
        rulers: vec![Some(ruler("romans", "augustus"))],
        ..SkirmishSetup::default()
    };
    let rulers = rulers_of(&crowd, &data);
    let others = all.len() - 1;
    for (index, dealt) in rulers[1..].iter().enumerate() {
        let dealt = dealt.as_ref().unwrap();
        assert_ne!(dealt.empire.0, "romans");
        let leaders = &data.get_empire(&dealt.empire).unwrap().leaders;
        let round = index / others;
        assert_eq!(dealt.leader, leaders[round % leaders.len()].id);
    }
}

#[test]
fn a_match_seats_its_rulers_with_their_starting_stock() {
    let setup = SkirmishSetup {
        ai_opponents: 1,
        rulers: vec![Some(ruler("romans", "julius_caesar"))],
        ..SkirmishSetup::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 7, &setup);
    let plain = SimRuntime::start_match(20, 7, &SkirmishSetup::against_ai(1, setup.difficulty)).0;
    runtime.capture_snapshot();
    let snapshot = runtime.get_snapshot().unwrap().clone();
    let me = &snapshot.players[0];
    assert_eq!(me.ruler, Some(ruler("romans", "julius_caesar")));
    let romans = load_empire_data()
        .get_empire(&EmpireId::new("romans"))
        .unwrap()
        .starting_resources;
    let mut plain = plain;
    plain.capture_snapshot();
    let without = plain.get_snapshot().unwrap().players[0].resources;
    assert_eq!(me.resources, without + romans);
    // The computer opponent leads an empire too.
    assert!(snapshot.players[1].ruler.is_some());

    // Their bonuses count from the first tick, and a client works out the
    // same from the snapshot.
    step(&mut runtime, 1);
    let mods = modifiers(&mut runtime, ME);
    assert_eq!(mods.build_speed_bonus, 10, "the Romans build faster");
    assert_eq!(mods.attack_percent.get(&UnitType::Infantry), Some(&10));
    let snapshot = runtime.get_snapshot().unwrap().clone();
    let seen = Modifiers::of_snapshot(
        &snapshot.players[0],
        &snapshot.entities,
        &GameData::embedded(),
    );
    assert_eq!(seen.build_speed_bonus, mods.build_speed_bonus);
    assert_eq!(seen.attack_percent, mods.attack_percent);
}

#[test]
fn an_empires_wider_borders_are_there_before_the_first_tick() {
    // How far player 1's border reaches as the match starts, and the
    // borders then.
    let started = |empire: &str, leader: &str| {
        let setup = SkirmishSetup {
            ai_opponents: 1,
            rulers: vec![Some(ruler(empire, leader))],
            ..SkirmishSetup::default()
        };
        let (runtime, _) = SimRuntime::start_match(20, 7, &setup);
        let claims = runtime.territory().claims().to_vec();
        let mine = claims
            .iter()
            .find(|claim| claim.owner == ME)
            .expect("a town center")
            .radius;
        (runtime, claims, mine)
    };
    // Caesar adds nothing to borders; the Chinese add a tile, and so does
    // Augustus.
    let (_, _, plain) = started("romans", "julius_caesar");
    for (empire, leader) in [("chinese", "qin_shi_huang"), ("romans", "augustus")] {
        let (mut runtime, claims, radius) = started(empire, leader);
        assert_eq!(radius, plain + 1.0, "{empire} under {leader}");
        // And the first tick finds nothing to change.
        step(&mut runtime, 1);
        assert_eq!(runtime.territory().claims(), claims.as_slice());
    }
}

/// The hit points `ours` and `theirs` have lost once both have struck a
/// first blow at each other, one on one in open country.
fn first_blows(runtime: &mut SimRuntime, unit: UnitType, spot: (f32, f32)) -> (u32, u32) {
    let ours = spawn_unit_at(runtime, unit, ME, spot);
    let theirs = spawn_unit_at(runtime, unit, RIVAL, (spot.0 + 1.5, spot.1));
    let lost = |runtime: &SimRuntime, id| {
        entity(runtime, id)
            .and_then(|e| e.health)
            .map_or(u32::MAX, |(left, max)| max - left)
    };
    for _ in 0..20 * 30 {
        step(runtime, 1);
        if lost(runtime, ours) > 0 && lost(runtime, theirs) > 0 {
            break;
        }
    }
    (lost(runtime, ours), lost(runtime, theirs))
}

#[test]
fn a_leaders_soldiers_strike_harder_and_stand_firmer() {
    // Equals lose as much as each other.
    let (mut runtime, layout) = rich_runtime(51);
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let (ours, theirs) = first_blows(&mut runtime, UnitType::Infantry, spot);
    assert_eq!(ours, theirs);
    assert!(ours > 0);

    // Caesar's infantry strike 10% harder: a point more for a Hoplite.
    let (mut runtime, layout) = rich_runtime(51);
    lead(&mut runtime, ME, ruler("romans", "julius_caesar"));
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let (ours_caesar, theirs_caesar) = first_blows(&mut runtime, UnitType::Infantry, spot);
    assert_eq!(ours_caesar, ours);
    assert_eq!(theirs_caesar, theirs + 1);

    // Pericles' have a point more armour.
    let (mut runtime, layout) = rich_runtime(51);
    lead(&mut runtime, ME, ruler("greeks", "pericles"));
    let spot = no_mans_land(&runtime, &layout, 0.0);
    let (ours_pericles, theirs_pericles) = first_blows(&mut runtime, UnitType::Infantry, spot);
    assert_eq!(ours_pericles, ours - 1);
    assert_eq!(theirs_pericles, theirs);
}

#[test]
fn a_leaders_soldiers_march_faster() {
    let walked = |ruler: Option<Ruler>| {
        let (mut runtime, layout) = rich_runtime(52);
        if let Some(ruler) = ruler {
            lead(&mut runtime, ME, ruler);
        }
        let spot = no_mans_land(&runtime, &layout, 0.0);
        let soldier = spawn_unit_at(&mut runtime, UnitType::Infantry, ME, spot);
        order(
            &mut runtime,
            ME,
            GameCommand::Move {
                entities: vec![soldier],
                target_x: spot.0 + 20.0,
                target_z: spot.1,
                facing: None,
            },
        );
        step(&mut runtime, 40);
        let (x, z) = at(&runtime, soldier);
        shared::distance(x, z, spot.0, spot.1)
    };
    let plain = walked(None);
    let caesar = walked(Some(ruler("romans", "julius_caesar")));
    assert!(plain > 1.0, "it walked {plain}");
    // A tenth faster, give or take the first step.
    assert!(caesar > plain * 1.08, "{caesar} against {plain}");
    // Augustus gives no speed.
    let augustus = walked(Some(ruler("romans", "augustus")));
    assert!(
        (augustus - plain).abs() < 1e-3,
        "{augustus} against {plain}"
    );
}

/// Player 1's modifiers a tick into a match they lead `empire` in under
/// `leader`, and the match.
fn leading(empire: &str, leader: &str) -> (SimRuntime, Modifiers) {
    let setup = SkirmishSetup {
        ai_opponents: 1,
        rulers: vec![Some(ruler(empire, leader))],
        ..SkirmishSetup::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 7, &setup);
    step(&mut runtime, 1);
    let mods = modifiers(&mut runtime, ME);
    (runtime, mods)
}

#[test]
fn naval_leaders_benefit_both_warship_lines_and_leave_fishing_boats_alone() {
    let (_, elizabeth) = leading("british", "elizabeth");
    let (_, peter) = leading("russians", "peter_the_great");
    for ship in [UnitType::Warship, UnitType::HeavyWarship] {
        assert_eq!(elizabeth.armor(ship), 1);
        assert_eq!(elizabeth.speed_percent.get(&ship), Some(&15));
        assert_eq!(peter.attack_percent.get(&ship), Some(&10));
    }
    assert_eq!(elizabeth.armor(UnitType::FishingBoat), 0);
    assert_eq!(elizabeth.speed(UnitType::FishingBoat, 3.0), 3.0);
    assert_eq!(peter.attack_bonus(UnitType::FishingBoat, 10), 0);
}

#[test]
fn the_french_koreans_and_spanish_bring_what_their_files_say() {
    let (_, plain) = leading("romans", "julius_caesar");

    // The French: richer fields and armoured horse; Louis XIV taxes his
    // lands from the start and stores more, Napoleon drills and shoots.
    let (_, louis) = leading("french", "louis_xiv");
    assert_eq!(louis.gather_rate_bonus.get(&ResourceType::Food), Some(&10));
    assert_eq!(louis.armor_bonus.get(&UnitType::Cavalry), Some(&1));
    assert_eq!(louis.tax_percent, 50);
    assert_eq!(louis.storage_bonus, plain.storage_bonus + 100);
    let (_, napoleon) = leading("french", "napoleon");
    assert_eq!(napoleon.tax_percent, 0);
    assert_eq!(
        napoleon.production_speed_bonus,
        plain.production_speed_bonus + 10
    );
    assert_eq!(
        napoleon.attack_percent.get(&UnitType::Catapult),
        Some(&15),
        "every tier of the siege factory's first engine"
    );

    // The Koreans: learning, and land that wears invaders down.
    let (_, sejong) = leading("koreans", "sejong");
    assert_eq!(
        sejong.gather_rate_bonus.get(&ResourceType::Knowledge),
        Some(&10)
    );
    assert_eq!(sejong.attrition_bonus, plain.attrition_bonus + 1);
    assert_eq!(sejong.research_discount, plain.research_discount + 5);
    let (_, yi) = leading("koreans", "yi_sun_sin");
    for ship in [UnitType::Warship, UnitType::HeavyWarship] {
        assert_eq!(yi.attack_percent.get(&ship), Some(&15));
        assert_eq!(yi.armor(ship), 1);
    }

    // The Spanish: taxes from the start, and a second city before any
    // research. Isabella's faith is a level of religion; her scouts hurry,
    // and her land units row faster.
    let (_, isabella) = leading("spanish", "isabella");
    assert_eq!(isabella.tax_percent, 25);
    assert_eq!(isabella.city_limit(), plain.city_limit() + 1);
    assert_eq!(isabella.city_border_bonus, 1);
    assert_eq!(isabella.city_range_bonus, 1);
    assert_eq!(isabella.city_hp_bonus, 25);
    assert_eq!(isabella.speed_percent.get(&UnitType::Scout), Some(&20));
    assert_eq!(isabella.water_speed_percent, 20);
    let (_, philip) = leading("spanish", "philip_ii");
    assert_eq!(philip.city_limit(), plain.city_limit() + 1);
    assert_eq!(philip.tax_percent, 25);
    assert_eq!(philip.tribute.gold, 10);
    assert_eq!(philip.armor_bonus.get(&UnitType::Infantry), Some(&1));
}

#[test]
fn philips_treasure_comes_in_every_minute() {
    // Two Spanish matches a minute in, alike but for the leader: both tax the
    // same land, and nothing else brings either any gold yet.
    let gold_after_a_minute = |leader: &str| {
        let (mut runtime, _) = leading("spanish", leader);
        step(&mut runtime, 20 * 61);
        runtime.capture_snapshot();
        runtime.get_snapshot().unwrap().players[0].resources.gold
    };
    assert_eq!(
        gold_after_a_minute("philip_ii"),
        gold_after_a_minute("isabella") + 10
    );
}
