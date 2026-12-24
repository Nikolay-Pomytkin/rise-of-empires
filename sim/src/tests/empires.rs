//! Empires and leaders: who leads what, and the bonuses they give.

use super::combat::{at, entity, no_mans_land, order, RIVAL};
use super::economy::{rich_runtime, step, ME};
use super::spawn_unit_at;
use crate::data::{load_empire_data, parse_empires, rulers_of, standing_effect, EmpireData};
use crate::*;
use shared::*;

pub(super) fn ruler(empire: &str, leader: &str) -> Ruler {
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
        .clone()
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
    for seed in 0..100 {
        let rulers = rulers_of(&setup, seed, &data);
        assert_eq!(rulers.len(), 5);
        assert_eq!(rulers[0], Some(ruler("romans", "augustus")));
        assert_eq!(rulers[1], None);
        // Each computer leads an empire nobody else does.
        let mut led = std::collections::BTreeSet::from(["romans"]);
        for dealt in &rulers[2..] {
            let dealt = dealt.as_ref().expect("a computer leads an empire");
            assert!(data.is_ruler(dealt), "{dealt:?}");
            assert!(led.insert(&dealt.empire.0), "{} twice", dealt.empire);
        }
        assert_eq!(rulers, rulers_of(&setup, seed, &data), "the same each time");
    }
}

/// Everyone in the data a player could lead, by empire.
fn everyone(data: &EmpireData) -> Vec<Ruler> {
    let mut all: Vec<Ruler> = Vec::new();
    for empire in data.empires.values() {
        all.extend(empire.leaders.iter().map(|leader| Ruler {
            empire: empire.id.clone(),
            leader: leader.id.clone(),
        }));
    }
    all.sort_by(|a, b| (&a.empire.0, &a.leader).cmp(&(&b.empire.0, &b.leader)));
    all
}

#[test]
fn every_ruler_is_met_about_as_often_as_any_other() {
    let data = load_empire_data();
    let everyone = everyone(&data);
    // From seeds that follow each other, and from seeds far apart.
    const MATCHES: u64 = 9_000;
    for (opponents, spread) in [
        (1, 1),
        (5, 1),
        (1, 0x9e37_79b9_7f4a_7c15),
        (7, u64::MAX / 9_001),
    ] {
        let setup = SkirmishSetup::against_ai(opponents, AiDifficulty::Medium);
        let mut met = std::collections::BTreeMap::new();
        for seed in 0..MATCHES {
            let rulers = rulers_of(&setup, seed.wrapping_mul(spread), &data);
            // By seat too: nobody is always the first.
            for (seat, ruler) in rulers.into_iter().enumerate().skip(1) {
                let ruler = ruler.expect("a computer leads an empire");
                let at = everyone.iter().position(|r| *r == ruler).unwrap();
                *met.entry((seat, at)).or_insert(0_u64) += 1;
            }
        }
        // 500 times each in every seat, give or take: a fifth more or less
        // than that is as good as never chance.
        let usual = MATCHES / everyone.len() as u64;
        for seat in 1..=usize::from(opponents) {
            for (at, ruler) in everyone.iter().enumerate() {
                let times = met.get(&(seat, at)).copied().unwrap_or(0);
                assert!(
                    (usual * 4 / 5..=usual * 6 / 5).contains(&times),
                    "{ruler:?} in seat {seat}: {times} times, not about {usual}"
                );
            }
        }
    }
}

#[test]
fn empires_come_round_again_only_once_all_are_taken() {
    // Three empires, for up to seven opponents.
    let mut data = load_empire_data();
    data.empires
        .retain(|id, _| ["romans", "greeks", "french"].contains(&id.0.as_str()));
    let others = |mine: &str| {
        everyone(&data)
            .iter()
            .filter(|r| r.empire.0 != mine)
            .count()
            / 2
    };
    for seed in 0..200 {
        for (mine, count) in [(None, 7), (Some(ruler("romans", "augustus")), 5)] {
            let setup = SkirmishSetup {
                rulers: vec![mine.clone()],
                ..SkirmishSetup::against_ai(count, AiDifficulty::Hard)
            };
            let rulers = rulers_of(&setup, seed, &data);
            let dealt: Vec<&Ruler> = rulers[1..].iter().flatten().collect();
            assert_eq!(dealt.len(), usize::from(count));
            let free = others(mine.as_ref().map_or("", |mine| &mine.empire.0));
            for (at, one) in dealt.iter().enumerate() {
                // Nobody leads the human's empire while another is free.
                assert_ne!(Some(&one.empire), mine.as_ref().map(|mine| &mine.empire));
                // An empire is dealt again once all have been, under its
                // other leader the second time.
                let before = &dealt[..at];
                let times = before.iter().filter(|r| r.empire == one.empire).count();
                assert_eq!(times, at / free, "{rulers:?}");
                let same = before.iter().filter(|r| r == &one).count();
                assert_eq!(same, times / 2, "{rulers:?}");
            }
        }
    }
    // Humans who lead every empire share them with the computers.
    let setup = SkirmishSetup {
        extra_humans: 2,
        rulers: ["romans", "greeks", "french"]
            .iter()
            .map(|id| everyone(&data).into_iter().find(|r| r.empire.0 == *id))
            .collect(),
        ..SkirmishSetup::against_ai(3, AiDifficulty::Hard)
    };
    let rulers = rulers_of(&setup, 3, &data);
    let theirs: std::collections::BTreeSet<&str> = rulers[3..]
        .iter()
        .map(|ruler| ruler.as_ref().unwrap().empire.0.as_str())
        .collect();
    assert_eq!(theirs.len(), 3, "{rulers:?}");
}

#[test]
fn another_empire_for_the_player_leaves_the_other_rivals_as_they_were() {
    let data = load_empire_data();
    let rivals = |mine: &Ruler, seed| {
        let setup = SkirmishSetup {
            rulers: vec![Some(mine.clone())],
            ..SkirmishSetup::against_ai(3, AiDifficulty::Medium)
        };
        rulers_of(&setup, seed, &data).split_off(1)
    };
    let (caesar, pericles) = (
        ruler("romans", "julius_caesar"),
        ruler("greeks", "pericles"),
    );
    let mut different = 0;
    for seed in 0..200 {
        let (one, other) = (rivals(&caesar, seed), rivals(&pericles, seed));
        // Those who are in neither's way come in the same order.
        let rest = |rivals: &[Option<Ruler>]| -> Vec<Ruler> {
            let rivals = rivals.iter().flatten().cloned();
            rivals
                .filter(|r| r.empire != caesar.empire && r.empire != pericles.empire)
                .collect()
        };
        let (one_rest, other_rest) = (rest(&one), rest(&other));
        let both = one_rest.len().min(other_rest.len());
        assert_eq!(one_rest[..both], other_rest[..both], "seed {seed}");
        different += usize::from(one != other);
        // And the other leader of the same empire changes nothing at all.
        assert_eq!(rivals(&ruler("romans", "augustus"), seed), one);
    }
    assert!(different > 50, "{different}");
}

#[test]
fn a_setup_can_name_whom_an_opponent_leads() {
    let data = load_empire_data();
    let (caesar, qin) = (
        ruler("romans", "julius_caesar"),
        ruler("chinese", "qin_shi_huang"),
    );
    for seed in 0..100 {
        let setup = SkirmishSetup {
            // Player 3 leads China; the others are dealt theirs, and so is
            // one who is given somebody who isn't in the data.
            rulers: vec![
                Some(caesar.clone()),
                None,
                Some(qin.clone()),
                Some(ruler("atlantis", "atlas")),
            ],
            ..SkirmishSetup::against_ai(4, AiDifficulty::Hard)
        };
        let rulers = rulers_of(&setup, seed, &data);
        assert_eq!(rulers[2], Some(qin.clone()));
        let empires: std::collections::BTreeSet<&str> = rulers
            .iter()
            .map(|r| r.as_ref().expect("everyone leads one").empire.0.as_str())
            .collect();
        assert_eq!(empires.len(), 5, "{rulers:?}");
        if seed < 3 {
            let (mut runtime, _) = SimRuntime::start_match(20, seed, &setup);
            runtime.capture_snapshot();
            let players = &runtime.get_snapshot().unwrap().players;
            let seated: Vec<_> = players.iter().map(|player| player.ruler.clone()).collect();
            assert_eq!(seated, rulers);
        }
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
    // lands from the start, stores more and keeps an academy, Napoleon
    // drills and shoots.
    let (_, louis) = leading("french", "louis_xiv");
    assert_eq!(louis.gather_rate_bonus.get(&ResourceType::Food), Some(&10));
    assert_eq!(louis.armor_bonus.get(&UnitType::Cavalry), Some(&1));
    assert_eq!(louis.tax_percent, 50);
    assert_eq!(louis.storage_bonus, plain.storage_bonus + 100);
    assert_eq!(louis.research_discount, plain.research_discount + 5);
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
    assert_eq!(yi.gather_rate_bonus.get(&ResourceType::Food), Some(&10));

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
fn archers_and_grain_back_the_leaders_of_ships_horses_and_frontiers() {
    let (_, plain) = leading("russians", "peter_the_great");
    let food = |who: &Modifiers| who.gather_rate_bonus.get(&ResourceType::Food).copied();
    assert_eq!(food(&plain), None);
    // Elizabeth's captains need not win alone, and her first citizens eat.
    let (_, elizabeth) = leading("british", "elizabeth");
    let archers = |who: &Modifiers| who.attack_percent.get(&UnitType::Archer).copied();
    assert_eq!((archers(&elizabeth), archers(&plain)), (Some(10), None));
    let british = load_empire_data();
    let british = british.get_empire(&EmpireId::new("british")).unwrap();
    assert_eq!(british.starting_resources.food, 100);
    // Alexander's horsemen are stronger, faster and well fed.
    let (_, alexander) = leading("greeks", "alexander");
    let horse = UnitType::Cavalry;
    assert_eq!(alexander.attack_percent.get(&horse), Some(&10));
    assert_eq!(alexander.speed_percent.get(&horse), Some(&10));
    assert_eq!(food(&alexander), Some(10));
    // Rome builds as fast under Augustus as under Caesar, and eats better.
    let (_, caesar) = leading("romans", "julius_caesar");
    let (_, augustus) = leading("romans", "augustus");
    assert_eq!(augustus.build_speed_bonus, caesar.build_speed_bonus);
    assert_eq!((food(&augustus), food(&caesar)), (Some(10), None));
}

#[test]
fn victoria_learns_and_pericles_lives_on_tribute() {
    let (_, plain) = leading("romans", "julius_caesar");
    // Victoria's inventors make research cheaper, beside her workshops and
    // her trade.
    let (_, victoria) = leading("british", "victoria");
    assert_eq!(victoria.research_discount, plain.research_discount + 5);
    let training = plain.production_speed_bonus + 10;
    assert_eq!(victoria.production_speed_bonus, training);
    assert_eq!(victoria.trade_bonus, plain.trade_bonus + 10);
    // Pericles pays for research what Alexander does, but his land pays
    // taxes from the start, and his infantry stand firmer.
    let (_, pericles) = leading("greeks", "pericles");
    let (_, alexander) = leading("greeks", "alexander");
    assert_eq!(pericles.research_discount, alexander.research_discount);
    assert_eq!((pericles.tax_percent, alexander.tax_percent), (25, 0));
    assert_eq!(pericles.armor(UnitType::Infantry), 1);
    // Nobody else's scholars come as cheap as the Chinese ones.
    let (_, qin) = leading("chinese", "qin_shi_huang");
    assert_eq!(qin.research_discount, plain.research_discount + 8);
    assert!(qin.research_discount > victoria.research_discount);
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
