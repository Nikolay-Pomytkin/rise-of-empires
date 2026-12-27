use super::*;
use crate::conquest::TURNS_PER_AGE;

fn world() -> Board {
    Board::world(&crate::load_empire_data()).unwrap()
}

fn start(board: &Board, human: &str) -> Campaign {
    Campaign::new(board, EmpireId::from(human), Starts::Historical, 42).unwrap()
}

fn restored(board: &Board, game: &Campaign) -> Campaign {
    let copy: Campaign = ron::from_str(&ron::to_string(game).unwrap()).unwrap();
    copy.validate(board).unwrap();
    assert_eq!(game, &copy);
    copy
}

#[test]
fn a_free_claim_uses_the_attack_but_not_the_redeployment() {
    let board = world();
    let mut game = start(&board, "british");
    let me = game.human.clone();
    let before = game.clone();
    let offer = game.preview(&board, "britain", "canada").unwrap();
    assert_eq!(offer.instant, Some(Instant::Claim));
    assert_eq!(offer.attacker_odds, 100);
    assert_eq!(game, before);
    assert!(game.attack(&board, "gaul", "rhine").is_err());
    assert!(game.move_army(&board, "britain", "canada").is_err());
    assert_eq!(game, before);

    game.attack(&board, "britain", "canada").unwrap();
    assert!(game.pending().is_none() && game.attack_used() && !game.move_used());
    assert_eq!(game.position.owner("canada"), Some(&me));
    assert_eq!(game.income(&me), before.income(&me) + 1);
    assert_eq!(game.army_limit(&me), before.army_limit(&me) + 1);
    assert!(game.attack(&board, "canada", "west").is_err());
    game.move_army(&board, "canada", "britain").unwrap();
    assert!(game.move_army(&board, "britain", "canada").is_err());
    assert!(game.recruit(&board, "canada").is_err());
    let mut copy = restored(&board, &game);
    copy.end_turn(&board).unwrap();
    assert_eq!(copy.completed_turns, 1);
    assert_eq!(copy.treasury(&me), before.treasury(&me) + copy.income(&me));
    assert!(!copy.attack_used() && !copy.move_used());
    let purse = copy.treasury(&me);
    copy.recruit(&board, "canada").unwrap();
    assert!(copy.recruit(&board, "canada").is_err());
    assert_eq!(copy.army_count(&me), 2);
    assert_eq!(copy.treasury(&me), purse - RECRUIT_COST);
}

#[test]
fn a_real_attack_freezes_the_board_and_accepts_one_result() {
    let board = world();
    let mut game = start(&board, "romans");
    let rhine = game.preview(&board, "italy", "rhine").unwrap();
    let west = game.preview(&board, "italy", "gaul").unwrap();
    game.attack(&board, "italy", "rhine").unwrap();
    assert_eq!(game.pending(), Some(&rhine));
    let before = game.clone();
    assert!(game.end_turn(&board).is_err());
    assert!(game.fortify(&board, "italy").is_err());
    assert!(game.auto_defend(&board).is_err());
    assert!(game.resolve(&board, west.token, Outcome::Victory).is_err());
    assert_eq!(before, game);
    game = restored(&board, &game);
    game.resolve(&board, rhine.token, Outcome::Victory).unwrap();
    assert!(game.resolve(&board, rhine.token, Outcome::Defeat).is_err());
    assert!(game.attack(&board, "rhine", "gaul").is_err());
    assert_eq!(game.position.owner("rhine"), Some(&game.human));
    assert!(game.position.has_army("rhine"));

    let mut lost = before;
    lost.resolve(&board, rhine.token, Outcome::Defeat).unwrap();
    assert_eq!(lost.position.owner("rhine"), None);
    assert!(lost.position.has_army("italy"));
    lost.end_turn(&board).unwrap();
    assert!(lost.resolve(&board, rhine.token, Outcome::Victory).is_err());
    assert_eq!(game.position.owner("rhine"), Some(&game.human));
}

#[test]
fn an_army_can_move_through_friendly_provinces_but_not_blocked_ones() {
    let board = world();
    let mut game = start(&board, "romans");
    game.position
        .owners
        .insert("north".into(), game.human.clone());
    assert!(game.move_army(&board, "italy", "north").is_err());
    game.position
        .owners
        .insert("rhine".into(), game.human.clone());
    game.move_army(&board, "italy", "north").unwrap();
    game.attack(&board, "north", "canada").unwrap();
    assert!(game.position.has_army("canada"));
    assert!(!game.position.has_army("north"));
}

#[test]
fn only_the_last_lost_army_regroups_at_home() {
    let board = world();
    let mut game = start(&board, "british");
    game.attack(&board, "britain", "canada").unwrap();
    game.end_turn(&board).unwrap();
    let mut two = game.clone();
    two.position
        .owners
        .insert("australasia".into(), two.human.clone());
    two.recruit(&board, "australasia").unwrap();
    for (state, regrouped) in [(&mut game, true), (&mut two, false)] {
        state.attack(&board, "canada", "east").unwrap();
        state
            .resolve(&board, state.pending().unwrap().token, Outcome::Defeat)
            .unwrap();
        assert!(!state.position.has_army("canada"));
        assert_eq!(state.position.has_army("britain"), regrouped);
        assert_eq!(state.army_count(&state.human), 1);
        restored(&board, state);
    }
}

#[test]
fn three_to_one_overruns_a_province_but_never_an_original_capital() {
    let board = world();
    let mut game = start(&board, "romans");
    for id in ["danube", "north", "steppe", "anatolia", "siberia"] {
        game.position.owners.insert(id.into(), game.human.clone());
        game.position.armies.insert(id.into());
    }
    game.position.armies.remove("russia");
    game.position
        .owners
        .insert("persia".into(), EmpireId::from("russians"));
    game.position.armies.insert("persia".into());
    let siege = game.preview(&board, "north", "russia").unwrap();
    assert_eq!(siege.attack_strength, 10);
    assert_eq!(siege.defense_strength, 3);
    assert_eq!(siege.instant, None);

    let mut front = start(&board, "romans");
    let france = EmpireId::from("french");
    front
        .position
        .owners
        .insert("maghreb".into(), france.clone());
    for id in ["sahel", "nile"] {
        front.position.owners.insert(id.into(), front.human.clone());
        front.position.armies.insert(id.into());
    }
    let cross = front.preview(&board, "italy", "maghreb").unwrap();
    assert_eq!(cross.attack_strength, 6);
    assert_eq!(cross.defense_strength, 2);
    assert_eq!(cross.instant, Some(Instant::Overrun));
    front.forts.insert("maghreb".into());
    let defended = front.preview(&board, "italy", "maghreb").unwrap();
    assert_eq!(defended.defense_strength, 4);
    assert_eq!(defended.instant, None);
    front.forts.clear();
    front.attack(&board, "italy", "maghreb").unwrap();
    assert!(front.pending().is_none() && front.attack_used());
    assert_eq!(front.position.owner("maghreb"), Some(&front.human));
}

#[test]
fn annexation_transfers_provinces_and_income_but_disbands_the_defeated_armies() {
    let board = world();
    let mut game = start(&board, "romans");
    let france = EmpireId::from("french");
    game.position.owners.insert("rhine".into(), france.clone());
    game.position.armies.insert("rhine".into());
    game.forts.insert("gaul".into());
    game.attack(&board, "italy", "gaul").unwrap();
    let battle = game.pending().unwrap();
    let [us, them] = battle.supplies.unwrap();
    assert_eq!((us.stone, us.food), (8, 0));
    assert_eq!((them.stone, them.food), (8, 10));
    assert_eq!(battle.expedition.defending_support, ["rhine"]);
    assert_eq!(battle.defense_strength, 9);
    game.resolve(&board, battle.token, Outcome::Victory)
        .unwrap();
    assert_eq!(game.income(&france), 0);
    assert_eq!(game.supplies(&board, &france), shared::ResourceBundle::ZERO);
    assert_eq!(game.supplies(&board, &game.human), us + them);
    assert_eq!(game.cards(Card::Reinforcements), 1);
    assert_eq!(game.cards(Card::Engineers), 0);
    assert_eq!(game.army_count(&france), 0);
    assert_eq!(game.army_count(&game.human), 1);
    assert_eq!(game.army_limit(&game.human), 3);
    assert_eq!(game.position.owner("rhine"), Some(&game.human));
    assert!(!game.fortified("gaul"));
    restored(&board, &game);
}

#[test]
fn malformed_saves_stale_forces_and_wrong_results_are_rejected() {
    let board = world();
    assert!(Campaign::new(&board, EmpireId::from("unknown"), Starts::Shuffled, 9).is_err());
    let mut game = start(&board, "romans");
    game.attack(&board, "italy", "gaul").unwrap();
    let token = game.pending().unwrap().token;
    let changes: [fn(&mut Campaign); 7] = [
        |c| c.seed += 1,
        |c| c.attacked = false,
        |c| c.pending.as_mut().unwrap().attacker_odds += 1,
        |c| {
            c.position.armies.insert("sahel".into());
        },
        |c| {
            c.position.owners.remove("korea");
        },
        |c| {
            c.forts.insert("nowhere".into());
        },
        |c| {
            c.tribute.remove("greeks");
        },
    ];
    for change in changes {
        let mut damaged = game.clone();
        change(&mut damaged);
        assert!(damaged.validate(&board).is_err());
    }
    game.position
        .owners
        .insert("rhine".into(), game.human.clone());
    game.position.armies.insert("rhine".into());
    let stale = game.clone();
    assert!(game.resolve(&board, token, Outcome::Victory).is_err());
    assert_eq!(game, stale);
}

#[test]
fn defense_interrupts_then_resumes_the_same_round_once() {
    let board = world();
    let mut game = start(&board, "romans");
    game.fortify(&board, "italy").unwrap();
    assert_eq!(game.treasury(&game.human), 0);
    assert!(game.fortify(&board, "italy").is_err());
    for _ in 0..40 {
        game.end_turn(&board).unwrap();
        if game.pending().is_some() {
            break;
        }
    }
    let turn = game.completed_turns;
    let defense = game
        .pending()
        .expect("eventually the capital comes under attack")
        .clone();
    assert!(defense.defending);
    assert_eq!(
        defense.supplies,
        Some([
            game.supplies(&board, &game.human),
            game.supplies(&board, &defense.expedition.attacker)
        ])
    );
    assert!(turn >= 2 * TURNS_PER_AGE);
    let mut auto = restored(&board, &game);
    auto.auto_defend(&board).unwrap();
    let mut manual = game.clone();
    manual
        .resolve(
            &board,
            defense.token,
            if defense.attacker_wins() {
                Outcome::Defeat
            } else {
                Outcome::Victory
            },
        )
        .unwrap();
    assert_eq!(manual, auto);

    let mut draw = game.clone();
    draw.resolve(&board, defense.token, Outcome::Draw).unwrap();
    assert_eq!(draw.completed_turns, turn + 1);
    assert!(draw.pending().is_none() && !draw.defeated());
    assert!(draw.fortified("italy"));
    assert!(draw
        .history()
        .iter()
        .any(|event| event.contains("ended in a draw")));
    assert!(draw
        .resolve(&board, defense.token, Outcome::Victory)
        .is_err());
    restored(&board, &draw);

    let mut victory = game.clone();
    victory
        .resolve(&board, defense.token, Outcome::Victory)
        .unwrap();
    assert!(victory.pending().is_none());
    assert_eq!(victory.completed_turns, turn + 1);
    assert!(!victory.defeated());
    assert!(victory
        .resolve(&board, defense.token, Outcome::Victory)
        .is_err());
    victory = restored(&board, &victory);
    victory.end_turn(&board).unwrap();
    assert!(victory.pending().is_none());
    assert_eq!(victory.completed_turns, turn + 2);
    game.resolve(&board, defense.token, Outcome::Defeat)
        .unwrap();
    assert!(game.defeated());
    assert!(game.end_turn(&board).is_err());
    restored(&board, &game);
}

#[test]
fn every_empire_can_observe_a_reproducible_war_without_early_eliminations() {
    let board = world();
    for starts in [Starts::Historical, Starts::Shuffled] {
        let mut survivors = [0; 8];
        let mut defenses = 0;
        let games = board
            .homelands
            .values()
            .flat_map(|human| [17, 42, 49, 73].map(|seed| (human, seed)));
        for (human, seed) in games {
            let mut game = Campaign::new(&board, human.clone(), starts, seed).unwrap();
            let mut copy = restored(&board, &game);
            for turn in 1..=24 {
                for state in [&mut game, &mut copy] {
                    let reprieve = state.targeted_last_turn;
                    state.end_turn(&board).unwrap();
                    if let Some(battle) = state.pending() {
                        assert!(!reprieve);
                        assert!(battle.defending);
                        // Hold the original seat indefinitely to measure the
                        // pace of rival expansion across all age boundaries.
                        assert!(turn > 2 * TURNS_PER_AGE);
                        defenses += 1;
                        state
                            .resolve(&board, battle.token, Outcome::Victory)
                            .unwrap();
                    }
                    assert_eq!(state.completed_turns, turn);
                    assert!(state.pending().is_none());
                }
                if turn <= 2 * TURNS_PER_AGE {
                    assert_eq!(game.tribute.len(), 9);
                }
                if turn == 2 * TURNS_PER_AGE {
                    assert!(game.position.owners.len() > 9);
                }
                if turn % 3 == 0 {
                    survivors[(turn / 3 - 1) as usize] += game.tribute.len();
                    copy = restored(&board, &copy);
                }
                assert_eq!(game, copy);
            }
        }
        assert!(defenses > 0);
        assert!(survivors[7] < survivors[1]);
        eprintln!(
            "{starts:?}, 36 observer games, survivors every 3 turns {survivors:?}, defenses {}",
            defenses / 2
        );
    }
}

#[test]
fn an_unbeaten_roman_campaign_can_end_at_the_last_capital() {
    let board = world();
    let mut game = start(&board, "romans");
    // Take every original capital via the open North Atlantic route, then
    // redeploy through friendly territory to cross the Adriatic.
    let route = [
        ("italy", "gaul"),
        ("gaul", "iberia"),
        ("iberia", "britain"),
        ("britain", "north"),
        ("north", "russia"),
        ("russia", "steppe"),
        ("steppe", "china"),
        ("china", "korea"),
        ("korea", "japan"),
        ("italy", "balkans"),
    ];
    for (from, to) in route {
        if game.winner().is_some() || game.position.owner(to) == Some(&game.human) {
            continue;
        }
        if !game.position.has_army(from) {
            let at = board
                .provinces
                .keys()
                .find(|id| game.can_move(&board, id, from).is_ok())
                .unwrap();
            game.move_army(&board, at, from).unwrap();
        }
        game.attack(&board, from, to).unwrap();
        if let Some(battle) = game.pending() {
            game.resolve(&board, battle.token, Outcome::Victory)
                .unwrap();
        }
        if game.winner().is_none() {
            game.end_turn(&board).unwrap();
            if let Some(battle) = game.pending() {
                game.resolve(&board, battle.token, Outcome::Victory)
                    .unwrap();
            }
            game = restored(&board, &game);
        }
    }
    assert_eq!(game.winner(), Some(&game.human));
    assert!(!game.defeated());
    assert!(game.position.owners.len() < board.provinces.len());
    assert!(game.end_turn(&board).is_err());
    assert!(game.attack(&board, "gaul", "rhine").is_err());
    assert!(game.fortify(&board, "gaul").is_err());
    restored(&board, &game);
}

#[test]
fn first_capture_pays_once_and_redeployment_is_only_a_march() {
    let board = world();
    let mut game = start(&board, "british");
    let from_legacy = ron::to_string(&game).unwrap().replace(",prizes:{}", "");
    assert_eq!(ron::from_str::<Campaign>(&from_legacy).unwrap(), game);
    let before = game.clone();
    let events = game.attack(&board, "britain", "canada").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].before, before.position);
    assert_eq!(events[0].action, Action::Captured);
    assert_eq!(events[0].earned, Some(Card::Reinforcements));
    let mut game = restored(&board, &game);
    let movement = game.move_army(&board, "canada", "britain").unwrap();
    assert_eq!(movement.action, Action::March);
    assert_eq!(movement.earned, None);
    assert_eq!(game.supplies(&board, &game.human).gold, 6);
    game.position.owners.remove("canada");
    assert_eq!(game.supplies(&board, &game.human).gold, 0);
    assert_eq!(
        game.sources(Card::Reinforcements).collect::<Vec<_>>(),
        ["canada"]
    );
    game.attacked = false;
    assert_eq!(
        game.attack(&board, "britain", "canada").unwrap()[0].earned,
        None
    );
    assert_eq!(game.cards(Card::Reinforcements), 1);
    assert_eq!(game.prize("canada"), None);
    assert_eq!(game.supplies(&board, &game.human).gold, 6);
}

#[test]
fn cards_cannot_be_burned_on_invalid_moves_or_swapped_after_launch() {
    let board = world();
    let mut game = start(&board, "british");
    game.earn("gaul");
    let before = game.clone();
    assert!(game
        .attack_with(&board, "britain", "canada", Some(Card::Reinforcements))
        .is_err());
    assert!(game
        .attack_with(&board, "britain", "gaul", Some(Card::Provisions))
        .is_err());
    assert_eq!(before, game);
    let unassisted = game.preview(&board, "britain", "gaul").unwrap();
    game.attack_with(&board, "britain", "gaul", Some(Card::Reinforcements))
        .unwrap();
    let mut game = restored(&board, &game);
    let battle = game.pending().unwrap().clone();
    assert_ne!(battle.token, unassisted.token);
    assert_eq!(battle.seed, unassisted.seed);
    assert_eq!(game.cards(Card::Reinforcements), 0);
    assert!(game
        .resolve(&board, unassisted.token, Outcome::Victory)
        .is_err());
    let mut forged = game.clone();
    forged.pending.as_mut().unwrap().card = None;
    assert!(forged.validate(&board).is_err());
    let events = game.resolve(&board, battle.token, Outcome::Draw).unwrap();
    assert_eq!(events[0].action, Action::Draw);
    assert_eq!(game.position, before.position);
    assert_eq!(game.cards(Card::Reinforcements), 0);
}

#[test]
fn engineers_require_friendly_unfortified_land_and_leave_the_treasury_alone() {
    let board = world();
    let mut game = start(&board, "romans");
    game.earn("rhine");
    game.earn("korea");
    let mut inland = game.clone();
    inland
        .attack_with(&board, "italy", "gaul", Some(Card::Fleet))
        .unwrap();
    assert_eq!(inland.cards(Card::Fleet), 0);
    assert_eq!(game.cards(Card::Fleet), 1);
    assert!(game.free_fort(&board, "rhine").is_err());
    assert_eq!(game.cards(Card::Engineers), 1);
    game.free_fort(&board, "italy").unwrap();
    assert!(game.fortified("italy"));
    assert_eq!(game.treasury(&game.human), 8);
    assert_eq!(game.cards(Card::Engineers), 0);
    assert!(!game.move_used() && !game.attack_used());
    game.earn("anatolia");
    assert!(game.free_fort(&board, "italy").is_err());
    assert_eq!(game.cards(Card::Engineers), 1);
}

#[test]
fn the_last_event_is_the_pending_invasion_and_a_defense_card_cannot_be_replayed() {
    let board = world();
    let mut game = start(&board, "romans");
    game.fortify(&board, "italy").unwrap();
    game.earn("east");
    for _ in 0..40 {
        let events = game.end_turn(&board).unwrap();
        if game.pending().is_some() {
            let invasion = events.last().unwrap();
            assert_eq!(invasion.action, Action::Invasion);
            assert_eq!(invasion.before, game.position);
            assert_eq!(invasion.to, "italy");
            break;
        }
        assert!(events.iter().all(|e| e.action != Action::Invasion));
    }
    let mut auto = game.clone();
    auto.auto_defend(&board).unwrap();
    assert_eq!(auto.cards(Card::Provisions), 1);
    game.defend_with(&board, Card::Provisions).unwrap();
    let mut game = restored(&board, &game);
    assert!(game.auto_defend(&board).is_err());
    assert!(game.defend_with(&board, Card::Provisions).is_err());
    let token = game.pending().unwrap().token;
    let events = game.resolve(&board, token, Outcome::Victory).unwrap();
    assert_eq!(events[0].action, Action::Repelled);
    assert_eq!(game.cards(Card::Provisions), 0);
    assert!(game.resolve(&board, token, Outcome::Victory).is_err());
}

#[test]
fn only_marked_provinces_pay_a_card_and_old_hands_keep_their_unmarked_cards() {
    let board = world();
    for card in Card::ALL {
        assert_eq!(
            board
                .provinces
                .keys()
                .filter(|id| Card::site(id) == Some(card))
                .count(),
            6
        );
    }
    let mut game = start(&board, "japanese");
    assert_eq!(game.prize("pacific"), None);
    assert_eq!(
        game.attack(&board, "japan", "pacific").unwrap()[0].earned,
        None
    );
    assert_eq!(game.supplies(&board, &game.human).food, 20);
    game.prizes.insert("pacific".into(), Prize::Ready);
    let mut old = restored(&board, &game);
    assert_eq!(old.cards(Card::Provisions), 1);
    old.attacked = false;
    old.attack_with(&board, "pacific", "mongolia", Some(Card::Provisions))
        .unwrap();
    assert_eq!(restored(&board, &old).cards(Card::Provisions), 0);
}

#[test]
fn a_neutral_has_no_income_and_an_old_battle_can_finish_without_it() {
    let board = world();
    let mut game = start(&board, "romans");
    game.attack(&board, "italy", "rhine").unwrap();
    let battle = game.pending.as_mut().unwrap();
    let [mine, rival] = battle.supplies.unwrap();
    assert_eq!(mine.stone, 8);
    assert_eq!(rival, shared::ResourceBundle::ZERO);
    battle.supplies.as_mut().unwrap()[0].stone += 1;
    assert!(game.validate(&board).is_err());
    game.pending.as_mut().unwrap().supplies = None;
    let mut legacy = restored(&board, &game);
    legacy
        .resolve(&board, legacy.pending().unwrap().token, Outcome::Victory)
        .unwrap();
    assert_eq!(legacy.supplies(&board, &legacy.human).stone, 16);
}

#[test]
fn buying_a_card_is_once_per_turn_and_cannot_be_rerolled_or_spent_twice() {
    let board = world();
    let mut game = start(&board, "romans");
    assert!(game.buy_card().is_err());
    game.end_turn(&board).unwrap();
    let before = game.treasury(&game.human);
    let mut retry = restored(&board, &game);
    game.buy_card().unwrap();
    retry.buy_card().unwrap();
    assert_eq!(game, retry);
    let card = game.bought_this_turn().unwrap();
    assert_eq!(game.treasury(&game.human), before - CARD_COST);
    assert_eq!(game.cards(card), 1);
    assert!(game.buy_card().is_err());
    assert_eq!(game, retry);
    game.attack_with(&board, "italy", "gaul", Some(card))
        .unwrap();
    let mut game = restored(&board, &game);
    let token = game.pending().unwrap().token;
    assert!(game.buy_card().is_err());
    assert_eq!(game.cards(card), 0);
    game.resolve(&board, token, Outcome::Defeat).unwrap();
    assert!(game.buy_card().is_err());
    game.end_turn(&board).unwrap();
    assert!(game.bought_this_turn().is_none());
    assert_eq!(game.cards(card), 0);
}

#[test]
fn strength_is_local_capped_paid_for_and_lost_only_on_direct_capture() {
    let board = world();
    let mut c = start(&board, "romans");
    let me = c.human.clone();
    assert_eq!(c.strength(&board, "italy"), 3);
    assert_eq!(c.strength(&board, "rhine"), 0);
    assert_eq!(c.strength(&board, "maghreb"), 4);
    assert!(c.improve(&board, "italy").is_err());
    c.fortify(&board, "italy").unwrap();
    assert_eq!(c.strength(&board, "italy"), 5);
    assert!(c.improve(&board, "italy").is_err());
    c.tribute.insert(me.0.clone(), 60);
    assert!(c.improve(&board, "gaul").is_err());
    c.improve(&board, "italy").unwrap();
    assert_eq!(c.treasury(&me), 60 - IMPROVE_COST);
    assert!(c.improve(&board, "italy").is_err());
    let mut c = restored(&board, &c);
    let expedition = c.preview(&board, "italy", "gaul").unwrap();
    assert_eq!(expedition.deployment.unwrap().strength, 3);

    let siege = c.forecast(&board, c.position.preview(&board, "gaul", "italy").unwrap());
    assert_eq!(siege.deployment.as_ref().unwrap().strength, 6);
    assert_eq!(siege.defense_strength, 8);
    c.pending = Some(siege.clone());
    assert!(c.improve(&board, "italy").is_err());
    let mut invalid = c.clone();
    invalid.improvements.insert("italy".into(), u8::MAX);
    assert!(invalid.validate(&board).is_err());
    c.resolve(&board, siege.token, Outcome::Defeat).unwrap();
    assert_eq!(c.strength(&board, "italy"), 3);
    restored(&board, &c);
}

#[test]
fn wonders_follow_the_province_across_annexation_and_are_bound_to_both_seats() {
    use crate::conquest::Landmark::*;
    let board = world();
    let mut c = start(&board, "romans");
    let me = c.human.clone();
    let france = EmpireId::from("french");
    c.position.owners.insert("andes".into(), me.clone());
    c.position.owners.insert("nile".into(), france.clone());
    c.position.owners.insert("maghreb".into(), france.clone());
    c.forts.insert("nile".into());
    c.improvements.insert("nile".into(), 1);
    let attack = c.preview(&board, "italy", "gaul").unwrap();
    let defense = c.forecast(&board, c.position.preview(&board, "gaul", "italy").unwrap());
    for b in [&attack, &defense] {
        assert_eq!(
            b.deployment.as_ref().unwrap().wonders,
            [vec![MachuPicchu], vec![Carthage, Pharos]]
        );
    }
    c.attack(&board, "italy", "gaul").unwrap();
    let mut invalid = c.clone();
    invalid
        .pending
        .as_mut()
        .unwrap()
        .deployment
        .as_mut()
        .unwrap()
        .wonders
        .swap(0, 1);
    assert!(invalid.validate(&board).is_err());
    c.resolve(&board, attack.token, Outcome::Victory).unwrap();
    assert_eq!(c.wonders(&board, &me), vec![MachuPicchu, Carthage, Pharos]);
    assert!(c.wonders(&board, &france).is_empty());
    assert_eq!(c.strength(&board, "nile"), 4);
    restored(&board, &c);
}

#[test]
fn unclaimed_wonders_and_old_pending_expeditions_do_not_grant_early_bonuses() {
    use crate::conquest::Landmark;
    let board = world();
    let mut c = start(&board, "romans");
    c.attack(&board, "italy", "maghreb").unwrap();
    assert!(c
        .pending()
        .unwrap()
        .deployment
        .as_ref()
        .unwrap()
        .wonders
        .iter()
        .all(Vec::is_empty));
    c.pending.as_mut().unwrap().deployment = None;
    let mut c = restored(&board, &c);
    c.resolve(&board, c.pending().unwrap().token, Outcome::Victory)
        .unwrap();
    assert_eq!(c.wonders(&board, &c.human), vec![Landmark::Carthage]);
    c.attacked = false;
    let next = c.preview(&board, "maghreb", "nile").unwrap();
    assert_eq!(
        next.deployment.unwrap().wonders,
        [vec![Landmark::Carthage], vec![]]
    );
}
