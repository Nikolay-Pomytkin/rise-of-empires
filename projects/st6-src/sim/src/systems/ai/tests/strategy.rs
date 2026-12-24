//! What a style changes: when an opponent goes to war, how it divides its
//! people, and how many cities it founds.
use super::*;
use Strategy::{Expansionist, Isolationist, Merchant, Warmonger};

/// The levels that play in styles.
const LEVELS: [AiDifficulty; 2] = [AiDifficulty::Medium, AiDifficulty::Hard];

#[test]
fn a_style_pays_for_what_it_has_more_of_with_less_of_something_else() {
    // Whatever temperament it comes on top of.
    for (level, seed) in LEVELS.into_iter().flat_map(|l| (0..100).map(move |s| (l, s))) {
        let own = AiProfile::for_opponent(level, seed, PlayerId(2));
        let [war, trade, keep, land] =
            [Warmonger, Merchant, Isolationist, Expansionist].map(|style| own.specialize(style));
        let who = format!("{level:?}, seed {seed}");
        // One goes to war in half the time, and the others after everybody
        // else would, each later than the one before.
        assert_eq!(war.first_attack, own.first_attack / 2, "{who}");
        for (style, minutes) in [(land, 3), (keep, 6), (trade, 10)] {
            let later = style.first_attack - own.first_attack;
            assert_eq!(later, minutes * 60 * 20, "{who}: {:?}", style.strategy);
        }
        // More soldiers for fewer hands...
        assert!(war.soldiers > own.soldiers && war.army_share > own.army_share, "{who}");
        assert!(war.work_share < own.work_share, "{who}");
        // ...and more hands for fewer soldiers, though never without any.
        for (less, more) in [(trade, land), (land, own)] {
            assert!(less.soldiers <= more.soldiers && less.soldiers > 1, "{who}");
            assert!(less.army_share < more.army_share, "{who}");
            assert!(less.work_share > more.work_share, "{who}");
        }
        assert_eq!(
            (keep.soldiers, keep.army_share, keep.work_share),
            (own.soldiers, own.army_share, own.work_share),
            "{who}"
        );
    }
}

/// How many cities `profile` founds, with room for them and research enough.
fn cities_founded(profile: &AiProfile, level: AiDifficulty, age: &str) -> usize {
    let civics = ["civic_1", "civic_2", "civic_3", "civic_4", "civic_5", "civic_6"];
    (1..10)
        .find(|&towns| {
            let mut table = ready_to_expand(level, towns, &civics);
            in_age(&mut table, age);
            let commands = table.decide_as(profile, 0, &mut fresh());
            !laid(&table, &commands).contains(&BuildingType::TownCenter)
        })
        .expect("an end to it")
}

#[test]
fn an_expansionist_founds_more_cities_than_anybody_else() {
    let hard = AiProfile::for_difficulty(AiDifficulty::Hard);
    for style in [Warmonger, Merchant, Isolationist] {
        let cities = cities_founded(&hard.specialize(style), AiDifficulty::Hard, "industrial_age");
        assert_eq!(cities, MAX_TOWNS as usize, "{style:?}");
    }
    let cities = cities_founded(
        &hard.specialize(Expansionist),
        AiDifficulty::Hard,
        "industrial_age",
    );
    assert_eq!(cities, MAX_TOWNS as usize + 2);
}
