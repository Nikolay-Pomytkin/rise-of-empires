use super::*;
use shared::{GameCommand, PlayerId, StampedCommand};

fn roman() -> World {
    let mut world = World::new(&sim::load_empire_data(), Vec::new()).unwrap();
    world.new_game.seed = 71;
    let caesar = world
        .new_game
        .rulers
        .iter()
        .position(|r| r.leader.0 == "julius_caesar")
        .unwrap();
    world.choose(caesar);
    world.play(Order::Start).unwrap();
    world.select("italy".into(), Pick::Army);
    world
}

#[test]
fn only_the_visible_setup_reports_once_per_visit() {
    use CampaignAction::*;
    let data = sim::load_empire_data();
    let draft = || World::new(&data, Vec::new()).unwrap();
    let mut game = Conquest {
        world: Some(draft()),
        ..default()
    };
    let ctx = egui::Context::default();
    let draw = |game: &mut Conquest, modal: bool| {
        ctx.run_ui(default(), |ui| {
            chart::show(
                ui.ctx(),
                game.world.as_mut(),
                &data,
                &crown::Art::default(),
                None,
                modal,
            );
        })
        .drop_without_applying_deltas();
    };
    // Merely creating or editing a draft, occlusion, and a save dialog
    // above setup are not views. A hidden frame cannot count later.
    game.world.as_mut().unwrap().choose(1);
    assert!(game.take_usage(true, true).is_empty());
    for _ in 0..2 {
        draw(&mut game, true);
        assert!(game.take_usage(true, true).is_empty());
    }
    draw(&mut game, false);
    assert!(game.take_usage(true, false).is_empty());
    assert!(game.take_usage(true, true).is_empty());
    draw(&mut game, false);
    assert!(game.take_usage(false, true).is_empty());
    assert!(game.take_usage(true, true).is_empty());
    draw(&mut game, false);
    assert_eq!(game.take_usage(true, true), [(Setup, 0)]);
    for modal in [false, true, false] {
        draw(&mut game, modal);
        assert!(game.take_usage(true, true).is_empty());
    }
    game.world = Some(draft());
    draw(&mut game, false);
    assert_eq!(game.take_usage(true, true), [(Setup, 0)]);
}

#[test]
fn orders_report_once_without_tracking_previews_or_replaying_rewards() {
    use CampaignAction::*;
    let mut game = Conquest {
        world: Some(british()),
        ..default()
    };
    assert_eq!(game.take_usage(true, true), [(Historical, 1)]);
    let world = game.world.as_mut().unwrap();
    assert!(world.play(Order::Recruit).is_err());
    assert!(world.play(Order::Move).is_err());
    assert!(world.play(Order::Attack).is_err());
    world.select("canada".into(), Pick::Focus);
    assert!(world.usage.is_empty());
    world.play(Order::Attack).unwrap();
    assert_eq!(
        world.usage,
        [(FirstOrder, 1), (Capture, 1), (CardEarned, 1)]
    );
    assert!(world.play(Order::Attack).is_err());
    let run = world.run.clone().unwrap();
    world.select("canada".into(), Pick::Army);
    world.select("britain".into(), Pick::Province);
    world.play(Order::Move).unwrap();
    assert_eq!(
        game.take_usage(true, true),
        [(FirstOrder, 1), (Capture, 1), (CardEarned, 1)]
    );
    game.world.as_mut().unwrap().reopen(run);
    assert_eq!(game.take_usage(true, true), [(Resumed, 1)]);
    assert!(game.take_usage(true, true).is_empty());
    let world = game.world.as_mut().unwrap();
    world.select("canada".into(), Pick::Army);
    world.select("britain".into(), Pick::Province);
    world.play(Order::Move).unwrap();
    assert_eq!(game.take_usage(true, true), [(FirstOrderAfterResume, 1)]);
    game.world.as_mut().unwrap().play(Order::End).unwrap();
    assert_eq!(game.take_usage(true, true), [(EndTurn, 1)]);
}

#[test]
fn a_pending_attack_counts_as_an_order_but_resuming_it_does_not_repeat_it() {
    use CampaignAction::*;
    let mut game = Conquest {
        world: Some(roman()),
        ..default()
    };
    assert_eq!(game.take_usage(true, true), [(Historical, 1)]);
    let world = game.world.as_mut().unwrap();
    world.select("gaul".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    let run = world.run.clone().unwrap();
    assert!(run.campaign.pending().is_some());
    assert_eq!(game.take_usage(true, true), [(FirstOrder, 1)]);
    game.world.as_mut().unwrap().reopen(run);
    assert_eq!(game.take_usage(true, true), [(Resumed, 1)]);
    let world = game.world.as_mut().unwrap();
    let mut session = SimSession::default();
    session.start_saved(world.launch_pending().unwrap().unwrap());
    session.enqueue(GameCommand::Resign);
    session.advance(0.25, 5);
    world.resolve(&session).unwrap();
    assert!(world.resolve(&session).is_err());
    assert_eq!(game.take_usage(true, true), [(Attack, 1)]);
    game.world.as_mut().unwrap().play(Order::End).unwrap();
    assert_eq!(
        game.take_usage(true, true),
        [(FirstOrderAfterResume, 1), (EndTurn, 1)]
    );
}

#[test]
fn switching_reporting_off_discards_unreported_activity_and_pending_first_orders() {
    use crate::{
        settings::Settings,
        telemetry::{Telemetry, TelemetryPlugin},
    };
    use protocol::telemetry::Event;
    use CampaignAction::*;
    let mut app = App::new();
    let mut settings = Settings::default();
    settings.share_usage = false;
    settings.install_id = Some("a".repeat(32)); // Even with a stale ID.
    app.insert_resource(settings)
        .insert_resource(State::new(GameState::Conquest))
        .insert_non_send(SimSession::default())
        .insert_non_send(PendingLoad::default())
        .insert_resource(crate::account::Account::load_or_make())
        .init_resource::<GameSetupData>()
        .init_resource::<crate::history::MatchRecord>()
        .init_resource::<crate::ui::Tutorial>()
        .init_resource::<crate::ui::DevConsole>()
        .init_resource::<crate::render::AutoScale>()
        .init_resource::<crate::pacing::Seen>()
        .init_resource::<Time<Real>>()
        .insert_resource(Conquest {
            world: Some(roman()),
            ..default()
        })
        .add_plugins(TelemetryPlugin);
    let play = |app: &mut App, order: Order| {
        let mut game = app.world_mut().resource_mut::<Conquest>();
        let world = game.world.as_mut().unwrap();
        world.new_game.starts = Starts::Shuffled;
        world.play(order).unwrap();
        app.update();
    };
    app.update();
    app.update();
    assert!(app
        .world()
        .resource::<Telemetry>()
        .test_reports()
        .is_empty());
    app.world_mut().resource_mut::<Settings>().share_usage = true;
    play(&mut app, Order::Fortify); // No first order from an unobserved start.
    play(&mut app, Order::Start);
    app.world_mut().resource_mut::<Settings>().share_usage = false;
    app.update();
    app.world_mut().resource_mut::<Settings>().share_usage = true;
    play(&mut app, Order::End); // The previous start belonged to another ID.
    play(&mut app, Order::Start);
    play(&mut app, Order::End);
    let reports = app.world().resource::<Telemetry>().test_reports();
    let actions = reports
        .iter()
        .filter_map(|r| match r.event {
            Event::Campaign {
                action,
                campaign_discovery: true,
                ..
            } => Some(action),
            Event::Launch {
                campaign_discovery: true,
                ..
            } => None,
            _ => panic!("unexpected report"),
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actions,
        [Fortify, Shuffled, EndTurn, Shuffled, FirstOrder, EndTurn]
    );
    assert_ne!(
        reports.first().unwrap().install,
        reports.last().unwrap().install
    );
}

#[test]
fn playing_skipping_and_reopening_the_same_turn_keep_the_same_reward() {
    let mut world = british();
    let mut instant = british();
    instant.instant_turns = true;
    for w in [&mut world, &mut instant] {
        w.select("canada".into(), Pick::Focus);
        w.play(Order::Attack).unwrap();
    }
    assert!(instant.playback.is_none());
    let expected = instant.run.as_ref().unwrap();
    assert_eq!(expected.steps().len(), 1);
    assert_eq!(expected.steps()[0].method, chronicle::Method::Claim);
    assert_eq!(
        chronicle::Reel::new(&instant.board, expected, true).battles,
        0
    );
    let timeline = world.playback.as_mut().unwrap();
    let c = &world.run.as_ref().unwrap().campaign;
    assert_eq!(*c, expected.campaign);
    assert_eq!(c.cards(Card::Reinforcements), 1);
    assert_eq!(world.routes.supplies.unwrap().gold, 6);
    assert!(!world.routes.prizes.contains_key("canada"));
    assert!(timeline
        .frame(40., c)
        .unwrap()
        .position()
        .owner("canada")
        .is_none());
    assert_eq!(
        timeline.frame(41.4, c).unwrap().position().owner("canada"),
        Some(&c.human)
    );
    assert!(timeline.frame(42., c).is_none());
    world.reopen(expected.clone());
    assert!(world.playback.is_none());
    for w in [&mut world, &mut instant] {
        w.play(Order::End).unwrap();
    }
    let campaign = &world.run.as_ref().unwrap().campaign;
    let timeline = world.playback.as_mut().unwrap();
    assert!(timeline.frame(50., campaign).unwrap().count > 1);
    assert!(timeline.frame(120., campaign).is_none());
    assert_eq!(*campaign, instant.run.as_ref().unwrap().campaign);
}

fn british() -> World {
    let mut world = World::new(&sim::load_empire_data(), Vec::new()).unwrap();
    world.new_game.seed = 42;
    let ruler = world
        .new_game
        .rulers
        .iter()
        .position(|r| r.empire.0 == "british")
        .unwrap();
    world.choose(ruler);
    world.play(Order::Start).unwrap();
    world.select("britain".into(), Pick::Army);
    world
}

#[test]
fn a_featured_ruler_sets_the_draft_once_and_leaves_continue_available() {
    let data = sim::load_empire_data();
    let mut game = Conquest::default();
    let ruler = Ruler {
        empire: EmpireId::new("japanese"),
        leader: shared::LeaderId::new("tokugawa"),
    };
    let entry = archive::Entry {
        key: "continue".into(),
        name: "Continue".into(),
        when: 1,
        turn: 7,
        empire: "British Empire".into(),
        battle: false,
    };
    game.preset(&ruler);
    game.open_setup(&data, vec![entry]).unwrap();
    let world = game.world.as_ref().unwrap();
    assert_eq!(world.ruler(), &ruler);
    assert_eq!(
        world.new_game.preview.capital_of(&world.selected),
        Some(&ruler.empire)
    );
    assert_eq!(world.entries[0].key, "continue");
    assert!(world.run.is_none() && game.order.is_none());
    game.open_setup(&data, vec![]).unwrap();
    assert_eq!(game.world.unwrap().new_game.ruler, 0);
}

#[test]
fn every_ruler_has_a_matching_capital_and_a_playable_opening() {
    let data = sim::load_empire_data();
    let mut world = World::new(&data, Vec::new()).unwrap();
    for starts in [Starts::Historical, Starts::Shuffled] {
        for index in 0..world.new_game.rulers.len() {
            world.run = None;
            let draft = &mut world.new_game;
            draft.starts = starts;
            draft.seed = index as u64;
            draft.preview = Position::new(&world.board, starts, draft.seed);
            world.choose(index);
            let at = world.selected.clone();
            world.play(Order::Start).unwrap();
            assert_eq!(world.selected, at);
            assert!(world.source.is_none());
            assert!(world.routes.attacks.is_empty() && world.routes.moves.is_empty());
            world.select(at.clone(), Pick::Army);
            assert_eq!(world.source.as_deref(), Some(at.as_str()));
            let run = world.run.as_ref().unwrap();
            assert_eq!(run.campaign.position, world.new_game.preview);
            assert_eq!(run.campaign.position.owner(&at), Some(&run.ruler.empire));
            let mut choices = 0;
            for to in world.board.provinces()[&at].routes.keys() {
                if let Ok(battle) = run.campaign.preview(&world.board, &at, to) {
                    choices += 1;
                    let forecast = &world.routes.attacks[to];
                    assert_eq!(forecast.battle, battle);
                    assert_eq!(
                        forecast.plan.as_ref().unwrap().is_none(),
                        battle.instant.is_some()
                    );
                    if battle.instant.is_none() {
                        let plan = run.plan(&battle).unwrap();
                        assert_eq!(forecast.plan.as_ref().unwrap().as_ref(), Some(&plan));
                        assert_eq!(plan.setup.rulers[0].as_ref(), Some(&run.ruler));
                        assert_eq!((plan.start_age, plan.final_age), (1, 2));
                    }
                }
            }
            assert!(choices > 0);
            assert_eq!(world.routes.attacks.len(), choices);
            // Replay must preserve actual shuffled seats, not reroll from a seed.
            world.play(Order::End).unwrap();
            let run = world.run.as_ref().unwrap();
            let mut reel = chronicle::Reel::new(&world.board, run, true);
            reel.seek(run.steps(), 0);
            for id in world.board.provinces().keys() {
                assert_eq!(reel.owners.get(id), world.new_game.preview.owner(id));
            }
        }
    }
}

#[test]
fn expedition_resume_and_result_follow_the_actual_local_player_once() {
    for won in [false, true] {
        let mut world = roman();
        world.select("gaul".into(), Pick::Focus);
        assert_eq!(world.source.as_deref(), Some("italy"));
        world.play(Order::Attack).unwrap();
        let run = world.run.as_ref().unwrap().clone();
        let mut session = SimSession::default();
        session.start_saved(run.start().unwrap());
        session.advance(0.25, 5);
        assert!(world.resolve(&session).is_err());
        let save = SaveBody {
            sim: session.runtime.as_mut().unwrap().save().unwrap(),
            view: SavedView::default(),
        };
        let mut stale = save.clone();
        stale.sim.encounter.as_mut().unwrap().rival_troops += 1;
        assert!(run.resume(stale).is_err());
        let mut resumed = SimSession::default();
        let mut changed = save.clone();
        changed.sim.world ^= 1;
        assert!(run.resume(changed).unwrap().is_none());
        resumed.start_saved(run.resume(save).unwrap().unwrap());
        assert_eq!(session.tick(), resumed.tick());
        if won {
            let tick = resumed.tick() + 1;
            resumed
                .runtime
                .as_mut()
                .unwrap()
                .enqueue_commands(vec![StampedCommand::new(
                    tick,
                    PlayerId(2),
                    12,
                    GameCommand::Resign,
                )]);
        } else {
            resumed.enqueue(GameCommand::Resign);
        }
        resumed.advance(0.25, 5);
        resumed.remote = true;
        assert!(world.resolve(&resumed).is_err());
        resumed.remote = false;
        assert_eq!(
            world.resolve(&resumed).unwrap().0,
            if won {
                Outcome::Victory
            } else {
                Outcome::Defeat
            }
        );
        assert!(world.resolve(&resumed).is_err());
        assert_eq!(
            world
                .usage
                .iter()
                .filter(|(action, _)| *action == CampaignAction::Attack)
                .count(),
            1
        );
        let c = &world.run.as_ref().unwrap().campaign;
        assert_eq!(c.position.owner("gaul") == Some(&c.human), won);
        assert!(c.attack_used());
        assert!(world.routes.attacks.is_empty());
        if won {
            assert!(world.source.is_none());
            world.select("gaul".into(), Pick::Army);
            assert_eq!(world.routes.moves["italy"], ["gaul", "italy"]);
            world.select("italy".into(), Pick::Province);
            world.play(Order::Move).unwrap();
            assert!(world.routes.moves.is_empty());
            assert!(world.routes.attacks.is_empty());
        }
        world
            .run
            .as_ref()
            .unwrap()
            .campaign
            .validate(&world.board)
            .unwrap();
    }
}

#[test]
fn a_final_missile_in_a_checkpoint_returns_a_draw_to_the_board_once() {
    let mut world = roman();
    world.run.as_mut().unwrap().campaign.completed_turns = 21;
    world.select("gaul".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    let run = world.run.as_ref().unwrap();
    let position = run.campaign.position.clone();
    let mut sim = run.start().unwrap().runtime.save().unwrap();
    sim.missiles.fired = shared::launch_limit(2) as u8;
    sim.missiles.strikes.push(shared::Strike {
        owner: PlayerId::PLAYER_2,
        silo: shared::EntityId(9999),
        target: (0, 0),
        impact: sim.tick + 1,
    });
    let mut session = SimSession::default();
    let save = SaveBody {
        sim,
        view: default(),
    };
    session.start_saved(run.resume(save).unwrap().unwrap());
    assert!(world.resolve(&session).is_err());
    session.advance(0.25, 5);
    assert!(session.current.as_ref().unwrap().drawn());
    assert_eq!(world.resolve(&session).unwrap().0, Outcome::Draw);
    assert!(world.resolve(&session).is_err());
    let campaign = &world.run.as_ref().unwrap().campaign;
    assert_eq!(campaign.position, position);
    let run = world.run.as_ref().unwrap();
    assert_eq!(run.steps().len(), 1);
    assert_eq!(run.steps()[0].result, chronicle::Decision::Draw);
    let reel = chronicle::Reel::new(&world.board, run, true);
    assert_eq!((reel.wins, reel.battles), (0, 1));
    assert!(campaign.attack_used() && campaign.pending().is_none());
    campaign.validate(&world.board).unwrap();
    world.play(Order::End).unwrap();
}

#[test]
fn an_older_checkpoint_keeps_its_geography_and_regains_the_campaign_limits() {
    let mut world = roman();
    world.run.as_mut().unwrap().campaign.completed_turns = 6;
    world.select("gaul".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    let run = world.run.as_ref().unwrap();
    let mut plan = run.pending().unwrap();
    assert_eq!(plan.setup.geography, shared::Geography::CURRENT);
    plan.setup.geography = shared::Geography::Original;
    let sim = plan.start(DEFAULT_TICK_RATE).unwrap().save().unwrap();
    // Earlier checkpoints omitted ruins and both new fields from each setup.
    let older = ron::to_string(&sim)
        .unwrap()
        .replace(
            &format!("rules:{},", ron::to_string(&sim.setup.rules).unwrap()),
            "",
        )
        .replace(",geography:Original", "")
        .replace(
            &format!("ruins:{},", ron::to_string(&sim.ruins).unwrap()),
            "",
        );
    assert!(
        !older.contains("ruins:") && !older.contains("rules:") && !older.contains("geography:")
    );
    let save = SaveBody {
        sim: ron::from_str(&older).unwrap(),
        view: default(),
    };
    let mut session = SimSession::default();
    session.start_saved(run.resume(save).unwrap().unwrap());
    assert_eq!(session.info.as_ref().unwrap().setup(), &plan.setup);
    assert!(session.current.as_ref().unwrap().ruins.is_empty());
    session.enqueue(GameCommand::ReachAge {
        age: shared::AgeId::new("industrial_age"),
    });
    session.advance(0.25, 5);
    assert_eq!(
        session.current.as_ref().unwrap().players[0].current_age.0,
        "medieval_age"
    );
    session.enqueue(GameCommand::Resign);
    session.advance(0.25, 5);
    assert_eq!(world.resolve(&session).unwrap().0, Outcome::Defeat);
}

#[test]
fn a_defense_previews_only_the_invasion_and_its_actual_support() {
    let mut world = roman();
    world.new_game.seed = 10;
    world.play(Order::Start).unwrap();
    world.play(Order::Fortify).unwrap();
    for _ in 0..8 {
        world.play(Order::End).unwrap();
    }
    let run = world.run.as_ref().unwrap();
    let battle = run.campaign.pending().unwrap();
    assert!(battle.defending);
    assert_eq!(world.routes.attacks.len(), 1);
    assert!(world.routes.moves.is_empty());
    assert_eq!(world.source.as_deref(), Some("rhine"));
    assert_eq!(world.routes.attacks["italy"].battle, *battle);
    assert_eq!(battle.expedition.attacking_support, ["gaul"]);
    assert_eq!(
        world.routes.attacks["italy"].plan,
        Ok(Some(run.pending().unwrap()))
    );
    let mut restored = roman();
    restored.reopen(run.clone());
    assert_eq!(restored.routes.attacks["italy"].battle, *battle);
    restored.play(Order::Auto).unwrap();
    let played = restored.run.as_ref().unwrap();
    let reel = chronicle::Reel::new(&restored.board, played, true);
    assert_eq!((reel.battles, reel.seconds), (1, 0));
    assert_eq!(
        played.steps()[run.steps().len()].method,
        chronicle::Method::Automatic
    );
    assert!(restored
        .routes
        .attacks
        .values()
        .all(|f| !f.battle.defending));
}

#[test]
fn a_reloaded_capital_defense_returns_to_the_interrupted_turn() {
    let mut world = roman();
    world.new_game.seed = 42;
    world.play(Order::Start).unwrap();
    world.play(Order::Fortify).unwrap();
    for _ in 0..40 {
        world.play(Order::End).unwrap();
        if world.run.as_ref().unwrap().campaign.pending().is_some() {
            break;
        }
    }
    let run = world.run.as_ref().unwrap().clone();
    let plan = run.pending().unwrap();
    assert!(plan.defending);
    assert_eq!(world.selected, "italy");
    assert_eq!(plan.setup.rulers[0].as_ref(), Some(&run.ruler));
    let mut original = SimSession::default();
    original.start_saved(run.start().unwrap());
    let city = original.current.as_ref().unwrap().players[0]
        .capital
        .unwrap();
    original.enqueue(GameCommand::TownBell { city });
    original.advance(0.25, 5);
    let before = original.current.as_ref().unwrap();
    assert!(!before.ruins.is_empty());
    assert!(before.entities.iter().any(|e| {
        e.owner == Some(PlayerId::PLAYER_1)
            && e.citizen.as_ref().is_some_and(|c| {
                matches!(
                    c.activity,
                    shared::CitizenActivity::ToShelter | shared::CitizenActivity::Sheltered
                )
            })
    }));
    let save = SaveBody {
        view: SavedView::default(),
        sim: original.runtime.as_mut().unwrap().save().unwrap(),
    };
    for winner in [PlayerId(2), PlayerId::PLAYER_1] {
        world.reopen(run.clone());
        let mut session = SimSession::default();
        session.start_saved(run.resume(save.clone()).unwrap().unwrap());
        assert_eq!(
            session.current.as_ref().unwrap().compute_hash(),
            before.compute_hash()
        );
        let loser = if winner == PlayerId(2) {
            PlayerId::PLAYER_1
        } else {
            PlayerId(2)
        };
        let tick = session.tick() + 1;
        session
            .runtime
            .as_mut()
            .unwrap()
            .enqueue_commands(vec![StampedCommand::new(
                tick,
                loser,
                13,
                GameCommand::Resign,
            )]);
        session.advance(0.25, 5);
        let held = winner == PlayerId::PLAYER_1;
        assert_eq!(
            world.resolve(&session).unwrap().0,
            if held {
                Outcome::Victory
            } else {
                Outcome::Defeat
            }
        );
        assert!(world.resolve(&session).is_err());
        let c = &world.run.as_ref().unwrap().campaign;
        assert_eq!(c.defeated(), !held);
        assert_eq!(world.recap.is_some(), !held);
        if let Some(reel) = &world.recap {
            assert_eq!((reel.wins, reel.battles), (0, 1));
            assert_eq!(reel.peak, 1);
        }
        assert_eq!(
            c.completed_turns,
            run.campaign.completed_turns + u32::from(held)
        );
        assert!(c.pending().is_none());
        c.validate(&world.board).unwrap();
    }
}

#[test]
fn named_saves_can_be_opened_before_starting_or_replacing_a_game() {
    let mut game = Conquest {
        world: Some(World::new(&sim::load_empire_data(), Vec::new()).unwrap()),
        ..default()
    };
    game.open_archive(true);
    assert!(!game.dialog_open());
    game.open_archive(false);
    assert!(game.dialog_open());
    assert!(game.world.unwrap().run.is_none());
}

/// Drive actual egui pointer presses, including the chart's foreground
/// panel over the map. Never opens a window or writes to the user's saves.
#[test]
fn a_returning_player_can_enter_from_the_menu_select_a_route_and_fight() {
    play_from_chart(1280., 720.);
    play_from_chart(840., 560.);
    play_from_chart(1024., 640.);
}

fn play_from_chart(width: f32, height: f32) {
    use egui::{Event, PointerButton, Pos2, RawInput, Rect, Shape};
    let data = sim::load_empire_data();
    let mut world = roman();
    world.run = None;
    world.source = None;
    // Exercise the painted layer and real hit geometry even without a GPU.
    world.atlas.pieces = Some(egui::TextureId::User(1));
    world.atlas.relief = Some(egui::TextureId::User(2));
    let ctx = egui::Context::default();
    let frame = |world: &mut World, events, label: &str| {
        let mut order = None;
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(width, height));
        let output = ctx.run_ui(
            RawInput {
                screen_rect: Some(screen),
                events,
                ..default()
            },
            |ui| {
                order = chart::show(
                    ui.ctx(),
                    Some(world),
                    &data,
                    &crown::Art::default(),
                    None,
                    false,
                );
            },
        );
        let button = output.shapes.iter().find_map(|shape| {
            if let Shape::Text(text) = &shape.shape {
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                if text.galley.text() == label && shape.clip_rect.contains(bounds.center()) {
                    return Some(bounds.center());
                }
            }
            None
        });
        output.drop_without_applying_deltas();
        (button, order)
    };
    let click = |world: &mut World, label: &str| {
        frame(world, vec![], label);
        let pos = frame(world, vec![], label)
            .0
            .unwrap_or_else(|| panic!("missing {label}"));
        let click = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: default(),
        };
        frame(world, vec![Event::PointerMoved(pos)], label);
        frame(world, vec![click(true)], label);
        frame(world, vec![click(false)], label).1
    };
    assert_eq!(click(&mut world, "Load"), Some(Order::Load));
    let caesar = world.new_game.ruler;
    assert_eq!(
        click(&mut world, "Augustus"),
        Some(Order::Choose(caesar + 1))
    );
    world.choose(caesar + 1);
    assert_eq!(
        click(&mut world, "Julius Caesar"),
        Some(Order::Choose(caesar))
    );
    world.choose(caesar);
    assert_eq!(click(&mut world, "Shuffled"), Some(Order::Shuffle));
    assert_eq!(click(&mut world, "Shuffle again"), Some(Order::Shuffle));
    assert_eq!(click(&mut world, "Hard"), None);
    assert_eq!(world.new_game.difficulty, AiDifficulty::Hard);
    assert_eq!(click(&mut world, "Historical"), Some(Order::Shuffle));
    assert_eq!(click(&mut world, "Medium"), None);
    assert_eq!(world.new_game.difficulty, AiDifficulty::Medium);
    assert_eq!(click(&mut world, "Begin campaign"), Some(Order::Start));
    world.play(Order::Start).unwrap();
    assert_eq!(world.routes.prizes["gaul"], Card::Reinforcements);
    assert!(!world.routes.prizes.contains_key("italy"));
    assert!(!world.routes.prizes.contains_key("iberia"));
    assert_eq!(world.routes.supplies.unwrap().stone, 8);
    assert_eq!(click(&mut world, "Orders"), None);
    assert_eq!(world.atlas.layer, atlas::Layer::Orders);
    let local = world.atlas.camera();
    assert!(local[2] > 1.);
    assert_eq!(click(&mut world, "Wonders"), None);
    assert_eq!(world.atlas.layer, atlas::Layer::Wonders);
    assert_eq!(world.atlas.camera()[2], 1.);
    assert_eq!(click(&mut world, "Rewards"), None);
    assert_eq!(world.atlas.layer, atlas::Layer::Rewards);
    assert_eq!(world.atlas.camera(), local);
    assert_eq!(click(&mut world, "Cards 0"), Some(Order::Cards));
    world.cards_open = true;
    assert_eq!(click(&mut world, "Back"), Some(Order::Cards));
    world.cards_open = false;
    assert_eq!(click(&mut world, "Routes"), Some(Order::Routes));
    world.destinations = true;
    assert_eq!(
        click(&mut world, "Army in Italy"),
        Some(Order::Select("italy".into(), Pick::Focus))
    );
    world.select("italy".into(), Pick::Focus);
    assert_eq!(click(&mut world, "Routes"), Some(Order::Routes));
    world.destinations = true;
    assert_eq!(
        click(&mut world, "Gaul  ·  Capital"),
        Some(Order::Select("gaul".into(), Pick::Focus))
    );
    world.select("gaul".into(), Pick::Focus);
    assert_eq!(click(&mut world, "End turn"), Some(Order::End));
    assert_eq!(click(&mut world, "Fight for Gaul"), Some(Order::Attack));
    world.play(Order::Attack).unwrap();
    assert_eq!(frame(&mut world, vec![], "End turn").0, None);
    assert_eq!(click(&mut world, "Log"), Some(Order::Journal));
    world.journal = true;
    assert_eq!(frame(&mut world, vec![], "Fight battle").0, None);
    assert_eq!(click(&mut world, "Back"), Some(Order::Journal));
    world.journal = false;
    assert_eq!(click(&mut world, "Fight battle"), Some(Order::Fight));

    let mut world = british();
    world.select("canada".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    assert_eq!(click(&mut world, "Skip"), Some(Order::Skip));
    world.playback = None;
    world.instant_turns = true;
    world.play(Order::End).unwrap();
    world.select("canada".into(), Pick::Army);
    world.select("east".into(), Pick::Focus);
    let base = world.routes.attacks["east"]
        .plan
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .human_troops;
    assert_eq!(click(&mut world, "Choose a card"), Some(Order::Cards));
    world.cards_open = true;
    assert_eq!(
        click(&mut world, "Random card · 12 tribute"),
        Some(Order::BuyCard)
    );
    let card = Card::Reinforcements;
    assert_eq!(
        click(&mut world, "Use in battle"),
        Some(Order::Reserve(Some(card)))
    );
    world.cards_open = false;
    world.reserved = Some(card);
    assert_eq!(click(&mut world, "Remove card"), Some(Order::Reserve(None)));
    world.select("canada".into(), Pick::Focus);
    assert!(world.reserved.is_none());
    assert_eq!(world.run.as_ref().unwrap().campaign.cards(card), 1);
    world.select("east".into(), Pick::Focus);
    world.reserved = Some(card);
    world.play(Order::Attack).unwrap();
    let run = world.run.as_ref().unwrap();
    assert_eq!(run.campaign.cards(card), 0);
    assert_eq!(
        run.pending().unwrap().human_troops,
        base + Card::EXTRA_TROOPS
    );
    world.reopen(run.clone());
    assert!(world.reserved.is_none());
    assert_eq!(
        world.run.as_ref().unwrap().pending().unwrap().human_troops,
        base + Card::EXTRA_TROOPS
    );

    let mut world = completed_rome();
    assert!(frame(&mut world, vec![], "End turn").0.is_none());
    assert_eq!(click(&mut world, "Replay"), None);
    assert!(world.recap.as_ref().unwrap().playing);
    assert_eq!(click(&mut world, "Pause"), None);
    assert!(!world.recap.as_ref().unwrap().playing);
    assert_eq!(click(&mut world, "Japan"), None);
    let i = world.recap.as_ref().unwrap().cursor;
    assert_eq!(world.run.as_ref().unwrap().steps()[i - 1].to, "japan");
    assert_eq!(click(&mut world, "End"), None);
    assert_eq!(
        world.recap.as_ref().unwrap().cursor,
        world.run.as_ref().unwrap().steps().len()
    );
    assert_eq!(click(&mut world, "Save"), Some(Order::Save));
    assert_eq!(click(&mut world, "New campaign"), Some(Order::NewCampaign));
    assert_eq!(click(&mut world, "Review map"), Some(Order::Review));
    world.recap.as_mut().unwrap().map_open = true;
    assert_eq!(click(&mut world, "Recap"), Some(Order::Review));
}

#[test]
fn a_battle_borrows_the_session_and_gives_back_the_last_skirmish_options() {
    use bevy::state::app::StatesPlugin;
    let mut world = roman();
    world.select("gaul".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    let setup = GameSetupData {
        difficulty: AiDifficulty::Hard,
        ai_opponents: 4,
        quick_battle: true,
        victory: shared::VictoryCondition::Classic,
        rules: shared::MatchRules {
            start_age: 7,
            fast_economy: true,
            peace: shared::Peace::TenMinutes,
            ..default()
        },
        seed: 485,
        ..default()
    };
    let mut app = App::new();
    app.add_plugins(StatesPlugin)
        .insert_state(GameState::Conquest)
        .insert_resource(sim::load_empire_data())
        .insert_resource(setup.clone())
        .insert_non_send(PendingLoad::default())
        .init_resource::<SaveReport>()
        .insert_resource(Conquest {
            world: Some(world),
            order: Some(Order::Fight),
            resolved: Some((Outcome::Defeat, "Earlier battle".into())),
            ..default()
        })
        .add_plugins(ConquestPlugin);
    app.update();
    assert!(app.world().resource::<Conquest>().in_battle());
    assert!(app.world().resource::<Conquest>().resolved.is_none());
    assert!(app.world().resource::<SaveReport>().loading);
    app.update();
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::InGame
    );
    let load = app
        .world_mut()
        .non_send_mut::<PendingLoad>()
        .0
        .take()
        .unwrap();
    assert!(load.runtime.encounter().is_some());
    assert_eq!(load.setup.human_count(), 1);
    assert_eq!(load.setup.ai_count(), 1);
    assert_eq!(load.setup.victory, shared::VictoryCondition::Capital);
    assert_eq!(
        load.setup.rules,
        shared::MatchRules {
            final_age: 2,
            ..default()
        }
    );
    let mut session = SimSession::default();
    session.start_saved(load);
    assert!(!app.world().resource::<GameSetupData>().quick_battle);
    session.enqueue(GameCommand::Resign);
    session.advance(0.25, 5);
    {
        let mut game = app.world_mut().resource_mut::<Conquest>();
        let result = game.world.as_mut().unwrap().resolve(&session).unwrap();
        game.resolved = Some(result);
        let mut queued = NextState::Pending(GameState::Paused);
        egui::Context::default()
            .run_ui(default(), |ui| {
                game.show_result(ui.ctx(), &session, &mut queued, None)
            })
            .drop_without_applying_deltas();
        assert!(matches!(queued, NextState::Unchanged));
        game.returning = true;
    }
    app.world_mut()
        .resource_mut::<NextState<GameState>>()
        .set(GameState::MainMenu);
    app.update();
    assert!(!app.world().resource::<Conquest>().in_battle());
    assert!(app.world().resource::<SaveReport>().loading);
    app.update();
    assert_eq!(
        *app.world().resource::<State<GameState>>().get(),
        GameState::Conquest
    );
    assert!(!app.world().resource::<SaveReport>().loading);
    let saved = app.world().resource::<GameSetupData>();
    assert_eq!(saved.skirmish_setup(), setup.skirmish_setup());
    assert!(saved.quick_battle);
    assert_eq!(saved.seed, 485);
}

/// Start the test program again between phases. A fresh process has no
/// in-memory board, selected ruler or pending result to fall back on.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn restart_during_a_battle_and_after_capturing_a_capital() {
    const STEP: &str = "ROE_TEST_CAMPAIGN_RESTART";
    let Ok(phase) = std::env::var(STEP) else {
        let root = std::env::temp_dir().join(format!(
            "roe-test-conquest-{}-{}",
            std::process::id(),
            random_u64()
        ));
        std::fs::create_dir(&root).unwrap();
        for phase in ["blocked", "save", "resolve", "reopen"] {
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .env(STEP, phase)
                .env("RISE_SAVES_DIR", &root)
                .args([
                    "--exact",
                    "conquest::tests::restart_during_a_battle_and_after_capturing_a_capital",
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{phase}: {} {}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
        assert!(root.join("conquest").is_dir());
        std::fs::remove_dir_all(root).unwrap();
        return;
    };
    let root = std::path::PathBuf::from(std::env::var_os("RISE_SAVES_DIR").unwrap());
    assert!(root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("roe-test-conquest-"));
    let mut world = World::new(&sim::load_empire_data(), archive::list()).unwrap();
    match phase.as_str() {
        "blocked" => {
            let mut world = roman();
            world.select("gaul".into(), Pick::Focus);
            // A regular file in place of the directory makes writes fail
            // even if the test is running as a privileged user.
            let blocker = root.join("conquest");
            std::fs::write(&blocker, b"blocked").unwrap();
            assert!(world.launch_attack().unwrap().is_none());
            std::fs::remove_file(blocker).unwrap();
            assert!(world.warning.is_some());
            assert!(world.run.as_ref().unwrap().pending().is_ok());
        }
        "save" => {
            let mut world = roman();
            world.select("gaul".into(), Pick::Focus);
            let loaded = world.launch_attack().unwrap().unwrap();
            let (saved, body) = archive::load("continue", &world.board).unwrap();
            assert!(body.is_none());
            assert_eq!(saved.pending().unwrap().seed, loaded.seed);
            let run = world.run.as_ref().unwrap();
            let mut session = SimSession::default();
            session.start_saved(loaded);
            session.advance(0.25, 5);
            let body = SaveBody {
                view: SavedView {
                    color: 3,
                    ..default()
                },
                sim: session.runtime.as_mut().unwrap().save().unwrap(),
            };
            archive::write("slot-gaul", "Crossing into Gaul", run, Some(&body)).unwrap();
        }
        "resolve" => {
            assert_eq!(world.entries.len(), 2);
            let (run, body) = archive::load("slot-gaul", &world.board).unwrap();
            let load = run.resume(body.unwrap()).unwrap().unwrap();
            assert_eq!(load.view.color, 3);
            assert_eq!(load.tick, 5);
            let mut session = SimSession::default();
            session.start_saved(load);
            world.run = Some(run);
            session
                .runtime
                .as_mut()
                .unwrap()
                .enqueue_commands(vec![StampedCommand::new(
                    6,
                    PlayerId(2),
                    1,
                    GameCommand::Resign,
                )]);
            session.advance(0.25, 5);
            assert_eq!(world.resolve(&session).unwrap().0, Outcome::Victory);
            world.remember();
            assert!(world.warning.is_none());
            world.select("gaul".into(), Pick::Army);
            world.select("rhine".into(), Pick::Focus);
            world.atlas.restore_camera([714., 190., 4.5]);
            world
                .checkpoint("slot-rhine", "Plan the next move")
                .unwrap();
        }
        "reopen" => {
            assert_eq!(world.entries.len(), 3);
            let (run, body) = archive::load("continue", &world.board).unwrap();
            assert!(body.is_none());
            assert!(run.campaign.pending().is_none());
            assert_eq!(run.campaign.position.owner("gaul"), Some(&run.ruler.empire));
            world.reopen(run);
            assert_eq!(world.selected, "gaul");
            assert!(world.source.is_none());
            let (plan, body) = archive::load("slot-rhine", &world.board).unwrap();
            assert!(body.is_none());
            world.reopen(plan);
            assert_eq!(world.selected, "rhine");
            assert_eq!(world.source.as_deref(), Some("gaul"));
            assert_eq!(world.atlas.camera(), [714., 190., 4.5]);
            let (old, battle) = archive::load("slot-gaul", &world.board).unwrap();
            assert!(battle.is_some());
            assert!(old.campaign.pending().is_some());
            assert_ne!(old.campaign.position.owner("gaul"), Some(&old.ruler.empire));
            world.reopen(old);
            assert_eq!(world.source.as_deref(), Some("italy"));
            assert_eq!(world.selected, "gaul");
        }
        _ => panic!("unknown phase"),
    }
}

#[test]
fn a_province_upgrade_refreshes_the_map_and_the_defense_plan_after_load() {
    let mut world = roman();
    world.instant_turns = true;
    assert_eq!(world.routes.strengths["italy"], 3);
    world.play(Order::Fortify).unwrap();
    assert_eq!(world.routes.strengths["italy"], 5);
    assert!(world.play(Order::Improve).is_err());
    for _ in 0..2 {
        world.play(Order::End).unwrap();
    }
    world.play(Order::Improve).unwrap();
    assert_eq!(world.routes.strengths["italy"], 6);
    let run = world.run.clone().unwrap();
    let mut world = roman();
    world.reopen(run);
    assert_eq!(world.routes.strengths["italy"], 6);
    for _ in 0..40 {
        world.play(Order::End).unwrap();
        let run = world.run.as_ref().unwrap();
        if let Some(b) = run.campaign.pending() {
            assert!(b.defending);
            let plan = run.pending().unwrap();
            assert_eq!(plan.deployment.as_ref().unwrap().strength, 6);
            assert_eq!(
                world.routes.attacks["italy"]
                    .plan
                    .as_ref()
                    .unwrap()
                    .as_ref(),
                Some(&plan)
            );
            return;
        }
    }
    panic!("The capital was never threatened.");
}

#[test]
fn a_wonder_is_listed_in_the_debrief_then_in_every_subsequent_forecast() {
    let mut world = roman();
    world.select("maghreb".into(), Pick::Focus);
    world.play(Order::Attack).unwrap();
    let run = world.run.as_ref().unwrap();
    let plan = run.pending().unwrap();
    assert!(plan.deployment.unwrap().wonders[0].is_empty());
    let mut session = SimSession::default();
    session.start_saved(run.start().unwrap());
    session
        .runtime
        .as_mut()
        .unwrap()
        .enqueue_commands(vec![StampedCommand::new(
            1,
            PlayerId(2),
            1,
            GameCommand::Resign,
        )]);
    session.advance(0.25, 5);
    let (result, summary) = world.resolve(&session).unwrap();
    assert_eq!(result, Outcome::Victory);
    assert!(summary.contains("Harbours of Carthage"));
    world.play(Order::End).unwrap();
    world.select("maghreb".into(), Pick::Army);
    assert!(!world.routes.attacks.is_empty());
    for f in world.routes.attacks.values() {
        assert!(f.battle.deployment.as_ref().unwrap().wonders[0]
            .contains(&sim::conquest::Landmark::Carthage));
    }
}

// Use the strategic simulation's unbeaten Roman route. Resolve only the
// battlefield outcomes here, keeping all rival turns and transfers intact.
fn finish_battle(world: &mut World, outcome: Outcome) {
    let run = world.run.as_mut().unwrap();
    if let Some(battle) = run.campaign.pending() {
        let turn = run.campaign.completed_turns;
        let events = run
            .campaign
            .resolve(&world.board, battle.token, outcome)
            .unwrap();
        world.show_events(
            events,
            turn,
            Some(chronicle::Method::Fought(600 + 73 * u64::from(turn))),
        );
    }
}

fn completed_rome() -> World {
    let mut world = roman();
    world.new_game.seed = 42;
    world.instant_turns = true;
    world.play(Order::Start).unwrap();
    for (from, to) in [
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
    ] {
        let c = &world.run.as_ref().unwrap().campaign;
        if c.winner().is_some() || c.position.owner(to) == Some(&c.human) {
            continue;
        }
        if !c.position.has_army(from) {
            let at = world
                .board
                .provinces()
                .keys()
                .find(|id| c.can_move(&world.board, id, from).is_ok())
                .unwrap()
                .clone();
            world.select(at, Pick::Army);
            world.select(from.into(), Pick::Province);
            world.play(Order::Move).unwrap();
        }
        world.select(from.into(), Pick::Army);
        world.select(to.into(), Pick::Province);
        world.play(Order::Attack).unwrap();
        finish_battle(&mut world, Outcome::Victory);
        if world.recap.is_none() {
            world.play(Order::End).unwrap();
            finish_battle(&mut world, Outcome::Victory);
        }
    }
    let c = &world.run.as_ref().unwrap().campaign;
    assert_eq!(c.winner(), Some(&c.human));
    world
}

#[test]
fn a_completed_campaign_replays_from_its_opening_to_exact_final_ownership() {
    let mut world = completed_rome();
    let run = world.run.as_ref().unwrap();
    let original = run.campaign.clone();
    assert!(run
        .chronicle
        .as_ref()
        .unwrap()
        .valid(&world.board, &original));
    let steps = run.steps();
    assert!(steps.iter().any(|s| !s.inherited.is_empty()));
    let reel = world.recap.as_mut().unwrap();
    assert_eq!(reel.cursor, steps.len());
    assert!(!reel.playing);
    assert!(reel.battles > 0 && reel.seconds > 0);
    assert_eq!(reel.wins, reel.battles);
    let end = reel.owners.clone();
    assert!(end.len() < world.board.provinces().len());
    let mut start = roman();
    start.new_game.seed = 42;
    start.play(Order::Start).unwrap();
    reel.seek(steps, 0);
    for id in world.board.provinces().keys() {
        assert_eq!(
            reel.owners.get(id),
            start.run.as_ref().unwrap().campaign.position.owner(id)
        );
    }
    reel.playing = true;
    for t in 0..(steps.len() + 1) * 20 {
        reel.advance(steps, t as f64 / 10.);
    }
    assert_eq!(reel.cursor, steps.len());
    assert!(!reel.playing);
    assert_eq!(reel.owners, end);
    reel.seek(steps, 1);
    reel.advance(steps, 500.);
    assert_eq!(reel.cursor, 1);
    assert_eq!(run.campaign, original);
    world.instant_turns = false;
    world.reopen(run.clone());
    assert!(world.recap.as_ref().unwrap().playing);
}

#[test]
fn review_routes_for_the_controls_guide() {
    use crate::ui::theme;
    let data = sim::load_empire_data();
    let ctx = egui::Context::default();
    let rect=egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(1600.,900.));
    ctx.set_fonts(theme::fonts());
    let tick=std::cell::Cell::new(0usize);
    for (i,(leader,start,target,camera,point)) in [
        ("elizabeth","britain","",[713.3,112.8,5.3],None),
        ("julius_caesar","italy","gaul",[744.8,152.2,5.3],Some(egui::pos2(699.,351.))),
        ("nobunaga","japan","korea",[1206.2,188.2,5.3],Some(egui::pos2(670.,376.))),
        ("peter_the_great","russia","",[894.,115.,4.6],None),
        ("peter_the_great","russia","siberia",[894.,115.,4.6],Some(egui::pos2(1350.,227.))),
    ].into_iter().enumerate() {
        let mut w = World::new(&data, Vec::new()).unwrap();
        w.new_game.seed = 71;
        let ruler=w.new_game.rulers.iter().position(|r|r.leader.0==leader).unwrap();
        w.choose(ruler);
        w.play(Order::Start).unwrap();
        let mut art=crown::Art::default();
        art.frame=Some(egui::TextureId::User(5));
        art.portraits.push((w.run.as_ref().unwrap().ruler.leader.clone(),egui::TextureId::User(10+i as u64)));
        w.atlas.pieces=Some(egui::TextureId::User(1));
        w.atlas.relief=Some(egui::TextureId::User(2));
        if !target.is_empty() {
            w.select(start.to_owned(),Pick::Army);
            if start!="russia"{w.select(target.to_owned(),Pick::Province);}
            assert!(w.routes.reaches(target));
        }
        w.atlas.restore_camera(camera);
        for step in 0..6 {
            let mut events=vec![egui::Event::PointerGone];
            if let Some(p)=point.filter(|_|step>=4) {events=vec![egui::Event::PointerMoved(p)];}
            let output=ctx.run_ui(egui::RawInput{screen_rect:Some(rect),events,..default()}, |ui|{
                let _=chart::show(ui.ctx(),Some(&mut w),&data,&art,None,false);
            });
            if step==0{theme::apply_atlas_style(&ctx);}
                        {
                use std::io::Write;
                let no = tick.get();
                tick.set(no+1);
                let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../out");
                std::fs::create_dir_all(&dir).unwrap();
                let mut file = std::io::BufWriter::new(std::fs::File::create(dir.join(format!("map{no:02}.txt"))).unwrap());
                let id = |t| match t {
                    egui::TextureId::Managed(n) => n as u32,
                    egui::TextureId::User(n) => 10000 + n as u32,
                };
                for (texture, patches) in &output.textures_delta.set {
                    for patch in patches {
                        let egui::ImageData::Color(image) = &patch.image;
                        let [x,y]=patch.pos.unwrap_or([0,0]);
                        let [w,h]=image.size;
                        for i in [1,id(*texture),x as u32,y as u32,w as u32,h as u32] { file.write_all(&i.to_le_bytes()).unwrap() }
                        for pixel in &image.pixels { file.write_all(&pixel.to_array()).unwrap(); }
                    }
                }
                if step==5 {
                    for c in ctx.tessellate(output.shapes.clone(),output.pixels_per_point) {
                        if let egui::epaint::Primitive::Mesh(m) = c.primitive {
                            for i in [2,id(m.texture_id),m.vertices.len() as u32,m.indices.len() as u32]{ file.write_all(&i.to_le_bytes()).unwrap() }
                            let cr = c.clip_rect;
                            for x in [cr.min.x,cr.min.y,cr.max.x,cr.max.y] {file.write_all(&x.to_le_bytes()).unwrap();}
                            for v in m.vertices {
                                for x in [v.pos.x,v.pos.y,v.uv.x,v.uv.y] {file.write_all(&x.to_le_bytes()).unwrap();}
                                file.write_all(&v.color.to_array()).unwrap();
                            }
                            for x in m.indices {file.write_all(&x.to_le_bytes()).unwrap();}
                        }
                    }
                }
            }

            output.drop_without_applying_deltas();
        }
    }
}

