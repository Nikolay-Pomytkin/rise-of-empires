//! What a style changes: when an opponent goes to war, how it divides its
//! people, and how many cities it founds.
use super::*;
use Strategy::{Balanced, Expansionist, Isolationist, Merchant, Warmonger};

/// The levels that play in styles.
const LEVELS: [AiDifficulty; 2] = [AiDifficulty::Medium, AiDifficulty::Hard];

#[test]
fn a_style_pays_for_what_it_has_more_of_with_less_of_something_else() {
    // Whatever temperament it comes on top of.
    for (level, seed) in LEVELS
        .into_iter()
        .flat_map(|level| (0..100).map(move |seed| (level, seed)))
    {
        let own = AiProfile::for_opponent(level, seed, PlayerId(2));
        let who = format!("{level:?}, seed {seed}");
        assert_eq!(own.specialize(Balanced), own, "{who}");
        let [war, land, keep, trade] =
            [Warmonger, Expansionist, Isolationist, Merchant].map(|style| own.specialize(style));

        // One goes to war before anybody else would, and the others after.
        let marches = [war, own, land, keep, trade].map(|profile| profile.first_attack);
        assert!(marches.is_sorted_by(|a, b| a < b), "{who}: {marches:?}");

        // More soldiers for fewer hands...
        assert!(war.soldiers > own.soldiers, "{who}");
        assert!(war.army_share > own.army_share, "{who}");
        assert!(war.work_share < own.work_share, "{who}");
        // ...and more hands for fewer soldiers, though never without any.
        for (less, more) in [(trade, land), (land, own)] {
            assert!(1 < less.soldiers && less.soldiers <= more.soldiers, "{who}");
            assert!(less.army_share < more.army_share, "{who}");
            assert!(less.work_share > more.work_share, "{who}");
        }
        assert!(land.soldiers < own.soldiers, "{who}");
        // Whoever stays at home has as many soldiers as anybody there.
        assert_eq!(keep.soldiers, own.soldiers, "{who}");
        assert_eq!(keep.army_share, own.army_share, "{who}");
        let more_hands = keep.work_share > own.work_share;
        assert_eq!(more_hands, level == AiDifficulty::Medium, "{who}");
    }
}

#[test]
fn a_warmonger_who_has_not_won_after_ten_minutes_of_war_settles_down() {
    let mut table = Table::new();
    in_age(&mut table, "industrial_age");
    table.state.population_cap = 200;
    // The army it aims for, the part that comes first, and its citizens.
    let aims = |profile: &AiProfile, now| {
        let mut aims = [0; 3];
        turn_orders_as(&table, profile, |turn| {
            turn.now = now;
            aims = [
                turn.army_wanted(),
                turn.army_floor(),
                turn.citizens_wanted(),
            ];
        });
        aims
    };
    for level in LEVELS {
        let own = AiProfile::for_difficulty(level);
        for style in [Expansionist, Isolationist, Merchant] {
            assert_eq!(own.specialize(style).settled, None, "{style:?}");
        }
        let war = own.specialize(Warmonger);
        let then = war.first_attack + 10 * 60 * 20;
        let [usual, at_war, later] = [aims(&own, then), aims(&war, then - 1), aims(&war, then)];
        // Many soldiers for few hands, and then as many hands as anybody
        // with a few more soldiers.
        for soldiers in [0, 1] {
            assert!(usual[soldiers] < later[soldiers], "{level:?}");
            assert!(later[soldiers] < at_war[soldiers], "{level:?}");
        }
        assert!(at_war[2] < usual[2], "{level:?}");
        assert_eq!(later[2], usual[2], "{level:?}");
    }
}

#[test]
fn the_tutorials_rival_stays_at_home() {
    let rival = AiProfile::for_opponent(AiDifficulty::Peaceful, 7, PlayerId(2));
    assert_eq!(rival.specialize(Balanced).first_attack, u64::MAX);
}

/// Whether `style` founds a city on Medium in `age`, with `towns` of them,
/// room for more and most of its army up.
fn founds_another(style: Strategy, age: &str, towns: usize) -> bool {
    let level = AiDifficulty::Medium;
    let civics = ["civic_1", "civic_2", "civic_3"];
    let mut table = ready_to_expand(level, towns, &civics);
    in_age(&mut table, age);
    let profile = AiProfile::for_difficulty(level).specialize(style);
    let commands = table.decide_as(&profile, 0, &mut fresh());
    laid(&table, &commands).contains(&BuildingType::TownCenter)
}

#[test]
fn on_medium_an_expansionist_founds_one_settlement_early_and_another_later() {
    assert!(founds_another(Expansionist, "classical_age", 1));
    assert!(!founds_another(Expansionist, "classical_age", 2));
    assert!(!founds_another(Expansionist, "medieval_age", 2));
    assert!(founds_another(Expansionist, "gunpowder_age", 2));
    assert!(!founds_another(Expansionist, "information_age", 3));
    // Nobody else claims land for its own sake there.
    for style in [Warmonger, Isolationist] {
        for age in ["classical_age", "gunpowder_age"] {
            assert!(!founds_another(style, age, 1), "{style:?}, {age}");
        }
    }
}
