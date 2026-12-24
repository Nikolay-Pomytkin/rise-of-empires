//! Who plays in which style.
use super::*;
use crate::data::{load_empire_data, EmpireData};
use shared::{Effect, EmpireDef, LeaderDef, Ruler};
use Strategy::{Balanced, Expansionist, Isolationist, Merchant, Warmonger};

/// Every ruler in the game's data, by empire.
fn everyone(empires: &EmpireData) -> Vec<Ruler> {
    let all = empires.all_empires().into_iter();
    all.flat_map(|empire| {
        empire.leaders.iter().map(|leader| Ruler {
            empire: empire.id.clone(),
            leader: leader.id.clone(),
        })
    })
    .collect()
}

/// An empire that gives `empire`, and its only leader, who gives `leader`.
fn ruler_of(empire: Vec<Effect>, leader: Vec<Effect>) -> (Ruler, EmpireData) {
    let leaders = vec![LeaderDef {
        effects: leader,
        ..LeaderDef::default()
    }];
    let def = EmpireDef {
        effects: empire,
        leaders,
        ..EmpireDef::default()
    };
    let ruler = Ruler {
        empire: def.id.clone(),
        leader: def.leaders[0].id.clone(),
    };
    let empires = [(def.id.clone(), def)].into();
    (ruler, EmpireData { empires })
}

/// The styles of Hard opponents who lead `rulers`.
fn styles(rulers: &[Option<&Ruler>], seed: u64, empires: &EmpireData) -> Vec<Strategy> {
    let opponents: Vec<_> = rulers.iter().map(|r| (AiDifficulty::Hard, *r)).collect();
    Strategy::of_opponents(&opponents, seed, empires)
}

#[test]
fn a_bonus_speaks_for_the_style_that_makes_use_of_it() {
    let points = |empire, leader| {
        let (ruler, empires) = ruler_of(empire, leader);
        Strategy::points(&ruler, &empires)
    };
    let attack = |unit| Effect::AttackBonus { unit, percent: 10 };
    let armour = |unit| Effect::ArmorBonus { unit, amount: 1 };
    let speed = |unit| Effect::SpeedBonus { unit, percent: 10 };
    let more = |resource| Effect::GatherRateBonus {
        resource,
        percent: 10,
    };
    let religion = Effect::CityDefenceBonus {
        border: 1,
        range: 1,
        hp_percent: 25,
    };
    let tribute = Effect::Tribute {
        resource: ResourceType::Gold,
        per_minute: 10,
    };
    for (style, bonuses) in [
        (
            Some(Warmonger),
            vec![
                attack(UnitType::Infantry),
                attack(UnitType::Trebuchet),
                armour(UnitType::Cavalry),
                armour(UnitType::Catapult),
                speed(UnitType::Archer),
                speed(UnitType::MountedArcher),
                Effect::ProductionSpeedBonus { percent: 10 },
                Effect::UnitAttackBonus { amount: 1 },
                Effect::NoAttrition,
            ],
        ),
        (
            Some(Merchant),
            vec![
                Effect::TradeBonus { percent: 10 },
                tribute,
                Effect::StorageBonus { amount: 100 },
                Effect::Taxation { percent: 50 },
                more(ResourceType::Gold),
                speed(UnitType::Caravan),
            ],
        ),
        (
            Some(Expansionist),
            vec![
                Effect::CityLimitBonus { amount: 1 },
                Effect::BorderBonus { tiles: 1 },
                Effect::WaterSpeed { percent: 20 },
                attack(UnitType::Warship),
                armour(UnitType::HeavyWarship),
                speed(UnitType::Warship),
            ],
        ),
        (
            Some(Isolationist),
            vec![
                religion,
                Effect::AttritionBonus { per_second: 1 },
                Effect::Healing { per_second: 1 },
                Effect::BuildSpeedBonus { percent: 10 },
                Effect::ResearchDiscount { percent: 5 },
                more(ResourceType::Knowledge),
            ],
        ),
        (
            None,
            vec![
                more(ResourceType::Food),
                more(ResourceType::Wood),
                speed(UnitType::Scout),
            ],
        ),
    ] {
        for bonus in bonuses {
            let from_the_leader = points(vec![], vec![bonus.clone()]);
            for (of, points) in Strategy::STYLES.into_iter().zip(from_the_leader) {
                assert_eq!(points > 0, Some(of) == style, "{bonus:?}: {of:?}");
            }
            // An empire's counts as much as its leader's, and both do.
            assert_eq!(points(vec![bonus.clone()], vec![]), from_the_leader);
            let both = points(vec![bonus.clone()], vec![bonus.clone()]);
            assert_eq!(both, from_the_leader.map(|one| one * 2), "{bonus:?}");
        }
    }
}

#[test]
fn leaders_play_as_their_bonuses_say() {
    let empires = load_empire_data();
    let everyone = everyone(&empires);
    for (style, leaders) in [
        (
            Warmonger,
            &[
                "napoleon",
                "alexander",
                "julius_caesar",
                "nobunaga",
                "ivan_the_terrible",
            ][..],
        ),
        (Isolationist, &["qin_shi_huang", "sejong"]),
        (Merchant, &["victoria"]),
        (Expansionist, &["isabella", "elizabeth"]),
    ] {
        for leader in leaders {
            let ruler = everyone.iter().find(|r| r.leader.0 == *leader).unwrap();
            assert_eq!(Strategy::suiting(ruler, &empires), [style], "{leader}");
        }
    }
    // A leader whose bonuses say nothing for any style needs a line for
    // them in `ai/styles.rs`: they would play a style drawn at random.
    for ruler in &everyone {
        let points = Strategy::points(ruler, &empires);
        assert!(points.iter().any(|&points| points > 0), "{ruler:?}");
    }
}

#[test]
fn an_opponent_alone_plays_what_suits_it_best() {
    let empires = load_empire_data();
    for ruler in &everyone(&empires) {
        let best = Strategy::suiting(ruler, &empires);
        for seed in 0..20 {
            let style = styles(&[Some(ruler)], seed, &empires);
            assert_eq!(style.len(), 1);
            assert!(best.contains(&style[0]), "{ruler:?}: {style:?}");
        }
    }

    // One torn between two styles plays either, as the seed has it, and
    // one who leads nobody any of the four.
    let (torn, empires) = ruler_of(
        vec![Effect::TradeBonus { percent: 10 }],
        vec![Effect::ProductionSpeedBonus { percent: 10 }],
    );
    assert_eq!(Strategy::suiting(&torn, &empires), [Merchant, Warmonger]);
    for (ruler, want) in [
        (Some(&torn), &[Merchant, Warmonger][..]),
        (None, &Strategy::STYLES),
    ] {
        let played: Vec<Strategy> = (0..200)
            .flat_map(|seed| styles(&[ruler], seed, &empires))
            .collect();
        assert!(played.iter().all(|style| want.contains(style)));
        for style in want {
            let times = played.iter().filter(|played| *played == style).count();
            assert!(times * want.len() >= 100, "{style:?}: {times} of 200");
        }
    }
}

#[test]
fn easy_opponents_and_the_tutorials_rival_have_no_style() {
    let empires = load_empire_data();
    let everyone = everyone(&empires);
    for level in [AiDifficulty::Easy, AiDifficulty::Peaceful] {
        let opponents: Vec<_> = everyone[..7].iter().map(|r| (level, Some(r))).collect();
        assert_eq!(
            Strategy::of_opponents(&opponents, 7, &empires),
            vec![Balanced; 7]
        );
    }
    // Beside others they take none of the styles away: these four get all.
    let mixed: Vec<_> = everyone[..5]
        .iter()
        .enumerate()
        .map(|(at, ruler)| {
            let easy = at == 1;
            let level = [AiDifficulty::Medium, AiDifficulty::Easy][usize::from(easy)];
            (level, Some(ruler))
        })
        .collect();
    let styles = Strategy::of_opponents(&mixed, 7, &empires);
    assert_eq!(styles[1], Balanced);
    assert!(Strategy::STYLES.iter().all(|style| styles.contains(style)));
}

/// The most points those with `points` can have together if no style is
/// taken twice, and how many ways there are to have them.
fn most_together(points: &[[u32; 4]], taken: [bool; 4]) -> (u32, usize) {
    let Some((first, rest)) = points.split_first() else {
        return (0, 1);
    };
    let mut best = (0, 0);
    for style in (0..4).filter(|&style| !taken[style]) {
        let mut taken = taken;
        taken[style] = true;
        let (others, ways) = most_together(rest, taken);
        let sum = first[style] + others;
        if ways > 0 && (best.1 == 0 || sum > best.0) {
            best = (sum, ways);
        } else if sum == best.0 {
            best.1 += ways;
        }
    }
    best
}

#[test]
fn four_in_a_row_share_out_the_styles_that_suit_them_best_together() {
    let empires = load_empire_data();
    let everyone = everyone(&empires);
    let mut dice = Dice(1);
    for seed in 0..2_000 {
        let count = 1 + dice.below(7) as usize;
        let rulers: Vec<Option<&Ruler>> = (0..count)
            .map(|_| everyone.get(dice.below(19) as usize))
            .collect();
        let styles = styles(&rulers, seed, &empires);
        assert_eq!(styles.len(), count);
        for (four, styles) in rulers.chunks(4).zip(styles.chunks(4)) {
            // All different, and none of them without one.
            for (at, style) in styles.iter().enumerate() {
                assert!(!styles[..at].contains(style), "{styles:?}");
                assert_ne!(*style, Balanced);
            }
            // No other way to hand them out has more points.
            let points: Vec<[u32; 4]> = four
                .iter()
                .map(|r| r.map_or([0; 4], |r| Strategy::points(r, &empires)))
                .collect();
            let place = |style| Strategy::STYLES.iter().position(|s| *s == style).unwrap();
            let have: u32 = points.iter().zip(styles).map(|(p, s)| p[place(*s)]).sum();
            assert_eq!(
                have,
                most_together(&points, [false; 4]).0,
                "{four:?}: {styles:?}"
            );
        }
        assert_eq!(styles, self::styles(&rulers, seed, &empires), "repeatable");
    }
}

#[test]
fn the_seed_decides_between_ways_that_suit_as_well() {
    let empires = load_empire_data();
    let everyone = everyone(&empires);
    let mut dice = Dice(2);
    for _ in 0..30 {
        let count = 1 + dice.below(4) as usize;
        let rulers: Vec<Option<&Ruler>> = (0..count)
            .map(|_| everyone.get(dice.below(24) as usize))
            .collect();
        let points: Vec<[u32; 4]> = rulers
            .iter()
            .map(|r| r.map_or([0; 4], |r| Strategy::points(r, &empires)))
            .collect();
        let (_, ways) = most_together(&points, [false; 4]);
        // Each comes up, about as often as the others.
        let mut times: BTreeMap<String, usize> = BTreeMap::new();
        for seed in 0..100 * ways as u64 {
            let styles = styles(&rulers, seed, &empires);
            *times.entry(format!("{styles:?}")).or_default() += 1;
        }
        assert_eq!(times.len(), ways, "{rulers:?}");
        assert!(
            times.values().all(|times| (50..=160).contains(times)),
            "{times:?}"
        );
    }
}

#[test]
fn a_style_bends_the_temperament_an_opponent_has() {
    let empires = load_empire_data();
    let everyone = everyone(&empires);
    for level in [AiDifficulty::Medium, AiDifficulty::Hard, AiDifficulty::Easy] {
        for seed in [0, 7, 15, u64::MAX] {
            // Seats 2 to 5, each leading someone else.
            let led = |player: PlayerId| everyone.get(usize::from(player.0) * 3);
            let mut players = AiPlayers::default();
            for id in 2..=5 {
                players.add(PlayerId(id), level, seed);
            }
            players.take_styles(seed, led, &empires);
            let opponents = [2, 3, 4, 5].map(|id| (level, led(PlayerId(id))));
            let styles = Strategy::of_opponents(&opponents, seed, &empires);
            for (id, style) in (2..=5).zip(styles) {
                let plain = AiProfile::for_opponent(level, seed, PlayerId(id));
                assert_eq!(plain.strategy, Balanced);
                let profile = players.profile(PlayerId(id)).unwrap();
                assert_eq!(profile, plain.specialize(style), "player {id}, seed {seed}");
                assert_eq!(profile.strategy, style);
            }
        }
    }
}
