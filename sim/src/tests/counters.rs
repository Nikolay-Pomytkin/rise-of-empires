//! Which soldier beats which, in staged fights that nobody steers.
//!
//! Infantry beat cavalry, archers beat infantry, cavalry beat archers and
//! mounted archers, and mounted archers, who keep their distance, beat
//! infantry: soldier for soldier, and coin for coin. Their numbers in
//! `units.roe` have to keep it so at every tier. The first and the last are
//! tried here. Siege engines beat nobody, but are worth their price at a
//! building.

use super::combat::{at, entity, hp, no_mans_land, order, two_player_match, RIVAL};
use super::economy::{step, ME};
use super::spawn_unit_at;
use crate::systems::{answer_to, expected};
use crate::*;
use shared::*;
use UnitType::{Archer, Cavalry, Infantry, MountedArcher};

const LAST_TIER: u8 = 4;
/// How many of the cheaper soldier fight on a side.
const SIDE: usize = 16;

/// So many of each soldier, the first of them in front.
type Army = Vec<(UnitType, usize)>;

fn price(unit: UnitType, tier: u8) -> u32 {
    let defs = GameData::embedded().unit_defs;
    defs.for_tier(unit, tier).expect("a tier").cost.total()
}

/// As many of `unit` as `money` buys, to the nearest.
fn worth(unit: UnitType, tier: u8, money: u32) -> usize {
    let price = price(unit, tier);
    ((money + price / 2) / price) as usize
}

/// A match with both players' soldiers at `tier`, and the two places the
/// armies meet from: out of sight of each other, on open land.
fn field(tier: u8) -> (SimRuntime, [(f32, f32); 2]) {
    let (mut runtime, bases) = two_player_match(VictoryCondition::Conquest);
    let upgrades: Vec<String> = GameData::embedded()
        .tech_tree
        .techs
        .iter()
        .filter(|tech| {
            tech.effects
                .iter()
                .any(|e| matches!(e, TechEffect::UnitUpgrade { tier: to, .. } if *to <= tier))
        })
        .map(|tech| tech.id.clone())
        .collect();
    for player in [ME, RIVAL] {
        let mut world = runtime.sim_world_mut();
        world.get_player_mut(player).unwrap().researched_techs = upgrades.clone();
    }
    let ends = [4.0, 18.0].map(|along| no_mans_land(&runtime, &bases[0], along));
    (runtime, ends)
}

#[test]
fn tanks_open_fire_at_range_and_spread_out_under_a_focus_order() {
    let (mut runtime, [from, to]) = field(LAST_TIER);
    // Three tanks approach the same enemy from a tight file. All three
    // must be able to shoot without driving into each other or the mark.
    let tanks = (0..3)
        .map(|_| spawn_unit_at(&mut runtime, Cavalry, ME, from))
        .collect::<Vec<_>>();
    let target = spawn_unit_at(&mut runtime, Cavalry, RIVAL, to);
    step(&mut runtime, 2);
    order(
        &mut runtime,
        ME,
        GameCommand::Attack {
            entities: tanks.clone(),
            target,
        },
    );
    let firing = |runtime: &SimRuntime| {
        tanks.iter().all(|&id| {
            entity(runtime, id)
                .and_then(|e| e.combat)
                .is_some_and(|c| c.target == target && c.strikes > 0)
        })
    };
    super::combat::until(&mut runtime, 150, firing);
    let other = at(&runtime, target);
    for (i, &id) in tanks.iter().enumerate() {
        let (x, z) = at(&runtime, id);
        assert!(distance(x, z, other.0, other.1) > 3.0, "fired at contact");
        for &ally in &tanks[..i] {
            let (ax, az) = at(&runtime, ally);
            assert!(distance(x, z, ax, az) > 1.8, "stacked tanks");
        }
    }
}

/// The share of its hit points `one` has left once `one` and `other` have
/// walked into each other, less the share `other` has left.
fn margin(
    runtime: &mut SimRuntime,
    ends: [(f32, f32); 2],
    one: &Army,
    other: &Army,
    first: PlayerId,
) -> f32 {
    let second = if first == ME { RIVAL } else { ME };
    let sides = [(first, one, 0), (second, other, 1)];
    let armies = sides.map(|(player, army, end)| {
        let (from, to) = (ends[end], ends[1 - end]);
        let gap = distance(from.0, from.1, to.0, to.1);
        let (ux, uz) = ((to.0 - from.0) / gap, (to.1 - from.1) / gap);
        army.iter()
            .flat_map(|(unit, count)| std::iter::repeat_n(*unit, *count))
            .enumerate()
            .map(|(i, unit)| {
                // Rows of eight, facing the enemy.
                let (row, file) = ((i / 8) as f32 * 0.8, ((i % 8) as f32 - 3.5) * 0.8);
                let spot = (from.0 - ux * row - uz * file, from.1 - uz * row + ux * file);
                spawn_unit_at(runtime, unit, player, spot)
            })
            .collect::<Vec<EntityId>>()
    });
    // They take on their tier.
    step(runtime, 2);
    let total = |runtime: &SimRuntime, army: &[EntityId]| -> f32 {
        army.iter().filter_map(|id| hp(runtime, *id)).sum::<u32>() as f32
    };
    let whole = [0, 1].map(|side| total(runtime, &armies[side]));
    for (player, _, end) in sides {
        let (target_x, target_z) = ends[1 - end];
        let entities = armies[end].clone();
        order(
            runtime,
            player,
            GameCommand::AttackMove {
                entities,
                target_x,
                target_z,
            },
        );
    }
    let mut left = whole;
    for _ in 0..240 {
        step(runtime, 10);
        left = [0, 1].map(|side| total(runtime, &armies[side]));
        if left.contains(&0.0) {
            break;
        }
    }
    // The survivors make way for the next fight.
    for (player, _, end) in sides {
        let entities = armies[end].clone();
        order(runtime, player, GameCommand::Delete { entities });
    }
    left[0] / whole[0] - left[1] / whole[1]
}

/// The same over two fights, each side coming first once.
fn fair_margin(runtime: &mut SimRuntime, ends: [(f32, f32); 2], one: &Army, other: &Army) -> f32 {
    let both = [ME, RIVAL].map(|first| margin(runtime, ends, one, other, first));
    (both[0] + both[1]) / 2.0
}

fn counters_hold(tier: u8) {
    let (mut runtime, ends) = field(tier);
    for (winner, loser) in [
        (Infantry, Cavalry),
        (MountedArcher, Infantry),
        (Archer, Infantry),
        (Cavalry, Archer),
        (Cavalry, MountedArcher),
    ] {
        let money = SIDE as u32 * price(winner, tier).min(price(loser, tier));
        for (what, ours, theirs) in [
            ("the same number", SIDE, SIDE),
            (
                "the same price",
                worth(winner, tier, money),
                worth(loser, tier, money),
            ),
        ] {
            let margin = fair_margin(
                &mut runtime,
                ends,
                &vec![(winner, ours)],
                &vec![(loser, theirs)],
            );
            // Clearly, but not without losses: only as many mounted archers
            // as infantry, at nearly twice the price, may come off unhurt.
            let unhurt = winner == MountedArcher && ours == theirs;
            let most = if unhurt { 1.01 } else { 0.95 };
            assert!(
                (0.2..most).contains(&margin),
                "tier {tier}, {what}: {ours} {winner:?} against {theirs} {loser:?} came to {margin:+.2}"
            );
            // Computer opponents pick their soldiers by an estimate of this,
            // here by how the loser would fare. No two fights with somebody
            // who rides off and turns again go quite alike.
            let estimate = -expected(loser, winner, tier);
            let near = if winner == MountedArcher { 0.3 } else { 0.2 };
            assert!(
                what == "the same number" || (margin - estimate).abs() < near,
                "tier {tier}: {winner:?} against {loser:?} came to {margin:+.2}, not {estimate:+.2}"
            );
        }
    }
}

/// For the price of any army of one soldier there is a mixed one that beats
/// it.
fn a_mixed_army_answers_each(tier: u8) {
    let (mut runtime, ends) = field(tier);
    let money = SIDE as u32 * price(Infantry, tier);
    for (plain, answer) in [
        (Infantry, Archer),
        (Archer, Cavalry),
        (Cavalry, Cavalry),
        (MountedArcher, Cavalry),
    ] {
        // Half the money on infantry, who stand in front, half on `answer`.
        let mixed = [Infantry, answer].map(|unit| (unit, worth(unit, tier, money / 2)));
        let margin = fair_margin(
            &mut runtime,
            ends,
            &mixed.to_vec(),
            &vec![(plain, worth(plain, tier, money))],
        );
        assert!(
            margin > 0.15,
            "tier {tier}: infantry and {answer:?} against {plain:?} of the same price came to {margin:+.2}"
        );
    }
}

/// What a computer opponent raises against an army of one kind beats it for
/// the same price.
fn an_answer_wins(tier: u8) {
    let (mut runtime, ends) = field(tier);
    let money = SIDE as u32 * price(Infantry, tier);
    for theirs in [Infantry, Archer, Cavalry, MountedArcher] {
        let answer: Army = answer_to(theirs, tier)
            .into_iter()
            .map(|(unit, share)| (unit, worth(unit, tier, (money as f32 * share) as u32)))
            .collect();
        let army = vec![(theirs, worth(theirs, tier, money))];
        let margin = fair_margin(&mut runtime, ends, &answer, &army);
        assert!(
            margin > 0.3,
            "tier {tier}: {answer:?} against {army:?} came to {margin:+.2}"
        );
    }
}

#[test]
fn computer_opponents_answer_every_kind_of_soldier() {
    an_answer_wins(1);
    an_answer_wins(LAST_TIER);
}

#[test]
fn each_soldier_beats_the_ones_it_should_at_the_first_tier() {
    counters_hold(1);
}

#[test]
fn each_soldier_beats_the_ones_it_should_at_the_last_tier() {
    assert_eq!(GameData::embedded().unit_defs.tiers(Infantry), LAST_TIER);
    counters_hold(LAST_TIER);
}

#[test]
fn no_army_of_one_soldier_beats_every_mixed_army() {
    a_mixed_army_answers_each(1);
    a_mixed_army_answers_each(LAST_TIER);
}

#[test]
fn siege_engines_are_worth_their_price_at_a_building() {
    // The same money in engines and in infantry brings a city down in about
    // the same time: infantry can fight besides, and engines strike from
    // afar.
    let data = GameData::embedded();
    let city = data
        .building_defs
        .for_type(BuildingType::TownCenter)
        .expect("a city");
    for tier in 1..=LAST_TIER {
        let harm = |unit: UnitType| {
            let def = data.unit_defs.for_tier(unit, tier).expect("a tier");
            let blow = def.damage_to_building(city.armor, 0) as f32;
            blow / def.attack_cooldown_ticks as f32 / def.cost.total() as f32
        };
        for engine in [UnitType::Catapult, UnitType::Trebuchet] {
            let share = harm(engine) / harm(Infantry);
            assert!(
                (0.75..=1.25).contains(&share),
                "tier {tier}: {engine:?} do {share:.2} of what infantry do"
            );
        }
    }
}

#[test]
fn an_army_keeps_together_on_the_march() {
    // Riders outrun infantry and engines fall behind, but by no more than a
    // quarter: over a hundred tiles nobody is a quarter of a minute off.
    let defs = GameData::embedded().unit_defs;
    for tier in 1..=LAST_TIER {
        let pace = |unit: UnitType| defs.for_tier(unit, tier).expect("a tier").speed;
        let infantry = pace(Infantry);
        assert_eq!(pace(Archer), infantry);
        for rider in [Cavalry, MountedArcher] {
            assert!(
                (1.1..=1.25).contains(&(pace(rider) / infantry)),
                "{rider:?}"
            );
        }
        for engine in [UnitType::Catapult, UnitType::Trebuchet] {
            assert!(
                (0.75..=0.95).contains(&(pace(engine) / infantry)),
                "{engine:?}"
            );
        }
        // Whoever scouts gets away from all of them.
        assert!(pace(UnitType::Scout) > pace(Cavalry));
    }
}
