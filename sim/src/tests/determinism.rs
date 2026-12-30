//! Determinism tests for the simulation

use crate::*;
use shared::*;

/// Test that the same seed produces the same RNG sequence
#[test]
fn test_rng_determinism() {
    let mut rng1 = SimRng::new(42);
    let mut rng2 = SimRng::new(42);

    let seq1: Vec<u64> = (0..1000).map(|_| rng1.next_u64()).collect();
    let seq2: Vec<u64> = (0..1000).map(|_| rng2.next_u64()).collect();

    assert_eq!(
        seq1, seq2,
        "RNG sequences should be identical with same seed"
    );
}

/// Test that different seeds produce different sequences
#[test]
fn test_rng_different_seeds() {
    let mut rng1 = SimRng::new(42);
    let mut rng2 = SimRng::new(43);

    let seq1: Vec<u64> = (0..100).map(|_| rng1.next_u64()).collect();
    let seq2: Vec<u64> = (0..100).map(|_| rng2.next_u64()).collect();

    assert_ne!(
        seq1, seq2,
        "Different seeds should produce different sequences"
    );
}

/// Test RNG reset functionality
#[test]
fn test_rng_reset() {
    let mut rng = SimRng::new(42);

    let first_run: Vec<u64> = (0..100).map(|_| rng.next_u64()).collect();
    rng.reset();
    let second_run: Vec<u64> = (0..100).map(|_| rng.next_u64()).collect();

    assert_eq!(
        first_run, second_run,
        "Reset RNG should produce same sequence"
    );
}

/// Test command ordering stability
#[test]
fn test_command_ordering() {
    let mut commands = vec![
        StampedCommand::new(
            10,
            PlayerId::PLAYER_2,
            0,
            GameCommand::Stop { entities: vec![] },
        ),
        StampedCommand::new(
            5,
            PlayerId::PLAYER_1,
            0,
            GameCommand::Stop { entities: vec![] },
        ),
        StampedCommand::new(
            10,
            PlayerId::PLAYER_1,
            0,
            GameCommand::Stop { entities: vec![] },
        ),
        StampedCommand::new(
            5,
            PlayerId::PLAYER_2,
            1,
            GameCommand::Stop { entities: vec![] },
        ),
        StampedCommand::new(
            5,
            PlayerId::PLAYER_2,
            0,
            GameCommand::Stop { entities: vec![] },
        ),
    ];

    commands.sort();

    // Expected order: tick 5 first, then tick 10
    // Within tick 5: player 1 first, then player 2
    // Within player 2: sequence 0 first, then sequence 1
    assert_eq!(commands[0].tick, 5);
    assert_eq!(commands[0].player_id, PlayerId::PLAYER_1);

    assert_eq!(commands[1].tick, 5);
    assert_eq!(commands[1].player_id, PlayerId::PLAYER_2);
    assert_eq!(commands[1].sequence, 0);

    assert_eq!(commands[2].tick, 5);
    assert_eq!(commands[2].player_id, PlayerId::PLAYER_2);
    assert_eq!(commands[2].sequence, 1);

    assert_eq!(commands[3].tick, 10);
    assert_eq!(commands[3].player_id, PlayerId::PLAYER_1);

    assert_eq!(commands[4].tick, 10);
    assert_eq!(commands[4].player_id, PlayerId::PLAYER_2);
}

/// Test command buffer drain ordering
#[test]
fn test_command_buffer_ordering() {
    let mut buffer = CommandBuffer::default();

    // Add commands out of order
    buffer.push_command(
        10,
        PlayerId::PLAYER_2,
        GameCommand::Stop { entities: vec![] },
    );
    buffer.push_command(
        5,
        PlayerId::PLAYER_1,
        GameCommand::Stop { entities: vec![] },
    );
    buffer.push_command(
        10,
        PlayerId::PLAYER_1,
        GameCommand::Stop { entities: vec![] },
    );
    buffer.push_command(
        5,
        PlayerId::PLAYER_2,
        GameCommand::Stop { entities: vec![] },
    );

    // Drain tick 5
    let tick5_commands = buffer.drain_for_tick(5);
    assert_eq!(tick5_commands.len(), 2);
    assert_eq!(tick5_commands[0].player_id, PlayerId::PLAYER_1);
    assert_eq!(tick5_commands[1].player_id, PlayerId::PLAYER_2);

    // Drain tick 10
    let tick10_commands = buffer.drain_for_tick(10);
    assert_eq!(tick10_commands.len(), 2);
    assert_eq!(tick10_commands[0].player_id, PlayerId::PLAYER_1);
    assert_eq!(tick10_commands[1].player_id, PlayerId::PLAYER_2);
}

#[test]
fn snapshots_and_hidden_state_follow_id_order_across_archetypes() {
    let snapshot = |ids: [u64; 3], cooldown| {
        let mut runtime = SimRuntime::init(20, 42);
        for id in ids {
            let mut entity = runtime.world_mut().spawn((
                SimEntity::new(EntityId(id)),
                Unit {
                    unit_type: UnitType::Infantry,
                    tier: 1,
                    move_speed: 2.0,
                },
                Combatant::default(),
                OrderQueue(vec![Waiting {
                    order: UnitOrder::Attack(EntityId(100)),
                    spot: None,
                }]),
            ));
            if id == 4 {
                // Without a position it still contributes to the digest,
                // but neither it nor its orders appear in the snapshot.
                entity.get_mut::<Combatant>().unwrap().flak_cooldown = cooldown;
            } else {
                entity.insert(SimPosition::new(id as f32, 0.0));
            }
        }
        runtime.capture_snapshot();
        runtime.get_snapshot().unwrap().clone()
    };
    let first = snapshot([9, 4, 1], 7);
    assert_eq!(first, snapshot([1, 4, 9], 7));
    let ids = [EntityId(1), EntityId(9)];
    assert!(first.entities.iter().map(|e| e.id).eq(ids));
    assert!(first.waiting.iter().map(|w| w.unit).eq(ids));
    assert_ne!(first.sim_digest, snapshot([9, 4, 1], 8).sim_digest);
}

/// Test snapshot hash consistency
#[test]
fn test_snapshot_hash_consistency() {
    let snapshot1 = WorldSnapshot {
        tick: 100,
        entities: vec![EntitySnapshot {
            id: EntityId::new(1),
            entity_type: EntityType::Unit(UnitType::Citizen),
            position: [1.0, 0.0, 2.0],
            owner: Some(PlayerId::PLAYER_1),
            health: Some((25, 25)),
            selected_by: vec![],
            citizen: None,
            production_queue: None,
            construction: None,
            workplace: None,
            fishing: None,
            inside: None,
            exploring: false,
            combat: None,
            assimilating: None,
            trade: None,
            facing: None,
            vocation: None,
            standing: None,
            merchant: None,
            gate_upgrades: Vec::new(),
            air: None,
            air_base: None,
        }],
        players: vec![PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::new(200, 200, 0),
            population: 1,
            population_cap: 5,
            current_age: AgeId::new("ancient_age"),
            researched_techs: vec![],
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: vec![],
            status: PlayerStatus::Playing,
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Vec::new(),
            ruler: None,
            rares: Vec::new(),
            looted: shared::ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }],
        sim_digest: 0,
        market: MarketPrices::default(),
        ruins: vec![],
        naval_fire: vec![],
        missiles: Default::default(),
        waiting: vec![],
    };

    let snapshot2 = snapshot1.clone();

    let hash1 = snapshot1.compute_hash();
    let hash2 = snapshot2.compute_hash();

    assert_eq!(
        hash1, hash2,
        "Identical snapshots should have identical hashes"
    );
}

/// Test that different snapshots produce different hashes
#[test]
fn test_snapshot_hash_different() {
    let snapshot1 = WorldSnapshot {
        tick: 100,
        entities: vec![],
        players: vec![PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::new(200, 200, 0),
            population: 1,
            population_cap: 5,
            current_age: AgeId::new("ancient_age"),
            researched_techs: vec![],
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: vec![],
            status: PlayerStatus::Playing,
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Vec::new(),
            ruler: None,
            rares: Vec::new(),
            looted: shared::ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }],
        sim_digest: 0,
        market: MarketPrices::default(),
        ruins: vec![],
        naval_fire: vec![],
        missiles: Default::default(),
        waiting: vec![],
    };

    let mut snapshot2 = snapshot1.clone();
    snapshot2.players[0].resources.food = 201;

    let hash1 = snapshot1.compute_hash();
    let hash2 = snapshot2.compute_hash();

    assert_ne!(
        hash1, hash2,
        "Different snapshots should have different hashes"
    );
}

/// Test resource bundle operations
#[test]
fn test_resource_bundle() {
    let mut resources = ResourceBundle::new(100, 100, 25);

    // Test can_afford
    assert!(resources.can_afford(&ResourceBundle::new(50, 50, 25)));
    assert!(!resources.can_afford(&ResourceBundle::new(150, 0, 0)));

    // Test subtract
    assert!(resources.subtract(&ResourceBundle::new(50, 50, 0)));
    assert_eq!(resources.food, 50);
    assert_eq!(resources.wood, 50);

    // Test add
    resources.add(&ResourceBundle::new(10, 20, 40));
    assert_eq!(resources.food, 60);
    assert_eq!(resources.wood, 70);
    assert_eq!(resources.stone, 65);
}

/// Test tick scheduler
#[test]
fn test_tick_scheduler() {
    let mut scheduler = TickScheduler::new(20);

    assert_eq!(scheduler.tick(), 0);

    scheduler.advance();
    assert_eq!(scheduler.tick(), 1);

    for _ in 0..99 {
        scheduler.advance();
    }
    assert_eq!(scheduler.tick(), 100);

    // Test time conversion
    assert_eq!(scheduler.tick_duration, 0.05); // 1/20
    assert_eq!(scheduler.ticks_to_seconds(20), 1.0);
    assert_eq!(scheduler.seconds_to_ticks(1.0), 20);
}

fn full_snapshot() -> WorldSnapshot {
    WorldSnapshot {
        tick: 7,
        entities: vec![
            EntitySnapshot {
                id: EntityId::new(1),
                entity_type: EntityType::Unit(UnitType::Citizen),
                position: [1.0, 0.0, 2.0],
                owner: Some(PlayerId::PLAYER_1),
                health: Some((25, 25)),
                selected_by: vec![],
                citizen: Some(CitizenState {
                    activity: CitizenActivity::Working,
                    building: Some(EntityId::new(2)),
                    facing: Some([3.0, 4.0]),
                }),
                production_queue: None,
                construction: None,
                workplace: None,
                fishing: None,
                inside: None,
                exploring: false,
                combat: None,
                assimilating: None,
                trade: None,
                facing: None,
                vocation: None,
                standing: None,
                merchant: None,
                gate_upgrades: Vec::new(),
                air: None,
                air_base: None,
            },
            EntitySnapshot {
                id: EntityId::new(2),
                entity_type: EntityType::Building(BuildingType::TownCenter),
                position: [0.0, 0.0, 0.0],
                owner: Some(PlayerId::PLAYER_1),
                health: Some((2400, 2400)),
                selected_by: vec![],
                citizen: None,
                production_queue: Some(ProductionQueueState {
                    rally: None,
                    items: vec![QueueItem {
                        kind: QueueKind::Unit(UnitType::Citizen),
                        ticks_remaining: 10,
                        total_ticks: 50,
                    }],
                }),
                construction: Some(0.5),
                workplace: Some(WorkplaceState {
                    resource: ResourceType::Food,
                    workers: 1,
                    slots: 2,
                    city_boost: 0,
                    nodes: vec![],
                }),
                fishing: None,
                inside: None,
                exploring: false,
                combat: None,
                assimilating: None,
                trade: None,
                facing: None,
                vocation: None,
                standing: None,
                merchant: None,
                gate_upgrades: Vec::new(),
                air: None,
                air_base: None,
            },
        ],
        players: vec![PlayerSnapshot {
            id: PlayerId::PLAYER_1,
            resources: ResourceBundle::new(200, 200, 0),
            population: 1,
            population_cap: 5,
            current_age: AgeId::new("ancient_age"),
            researched_techs: vec!["irrigation".to_string()],
            storage: ResourceBundle::ZERO,
            income: ResourceBundle::ZERO,
            ordered: vec![],
            status: PlayerStatus::Playing,
            capital: None,
            land_share: 0,
            settled_share: 0,
            wins_at: None,
            classic: Default::default(),
            trade_roads: Vec::new(),
            ruler: None,
            rares: Vec::new(),
            looted: shared::ResourceBundle::ZERO,
            goals: Vec::new(),
            resigned: false,
        }],
        sim_digest: 0,
        market: MarketPrices::default(),
        ruins: vec![],
        naval_fire: vec![],
        missiles: Default::default(),
        waiting: vec![WaitingOrders {
            unit: EntityId::new(1),
            orders: vec![UnitOrder::AttackMove { x: 4.0, z: 8.0 }],
        }],
    }
}

/// Every field a desync could hide in must move the hash.
#[test]
fn hash_covers_every_snapshot_field() {
    type Edit = fn(&mut WorldSnapshot);
    let edits: [(&str, Edit); 49] = [
        ("missiles fired", |s| s.missiles.fired += 1),
        ("naval fire", |s| {
            s.naval_fire.push(NavalShot {
                ship: EntityId(2),
                target: EntityId(1),
                flak: false,
            })
        }),
        ("missile preparing", |s| {
            s.missiles.silos.push(shared::Silo {
                id: EntityId(45),
                owner: PlayerId::PLAYER_1,
                state: shared::SiloState::Preparing { ready_at: 70 },
            })
        }),
        ("missile in flight", |s| {
            s.missiles.strikes.push(shared::Strike {
                silo: EntityId(45),
                owner: PlayerId::PLAYER_1,
                target: (-4, 8),
                impact: 90,
            })
        }),
        ("tick", |s| s.tick += 1),
        ("ancient ruins", |s| {
            s.ruins.push(Ruin {
                tile: (12, -24),
                pickup: None,
            })
        }),
        ("entity type", |s| {
            s.entities[0].entity_type = EntityType::Unit(UnitType::Infantry)
        }),
        ("tiny position change", |s| {
            s.entities[0].position[0] += 1e-5
        }),
        ("owner", |s| s.entities[0].owner = Some(PlayerId::PLAYER_2)),
        ("health", |s| s.entities[0].health = Some((24, 25))),
        ("selection", |s| {
            s.entities[0].selected_by.push(PlayerId::PLAYER_1)
        }),
        ("citizen activity", |s| {
            s.entities[0].citizen.as_mut().unwrap().activity = CitizenActivity::Building
        }),
        ("citizen building", |s| {
            s.entities[0].citizen.as_mut().unwrap().building = Some(EntityId::new(9))
        }),
        ("citizen facing", |s| {
            s.entities[0].citizen.as_mut().unwrap().facing = Some([3.0, 4.5])
        }),
        ("construction progress", |s| {
            s.entities[1].construction = Some(0.6)
        }),
        ("workplace workers", |s| {
            s.entities[1].workplace.as_mut().unwrap().workers = 2
        }),
        ("workplace resource", |s| {
            s.entities[1].workplace.as_mut().unwrap().resource = ResourceType::Wood
        }),
        ("fishing", |s| {
            s.entities[1].fishing = Some(FishingState {
                node: EntityId(9),
                casting: true,
            })
        }),
        ("inside a building", |s| {
            s.entities[1].inside = Some(EntityId(9))
        }),
        ("gold", |s| s.players[0].resources.gold += 1),
        ("knowledge", |s| s.players[0].resources.knowledge += 1),
        ("research queued", |s| {
            s.entities[1].production_queue.as_mut().unwrap().items[0].kind =
                QueueKind::Research("irrigation".into())
        }),
        ("queue progress", |s| {
            s.entities[1].production_queue.as_mut().unwrap().items[0].ticks_remaining -= 1
        }),
        ("queued unit type", |s| {
            s.entities[1].production_queue.as_mut().unwrap().items[0].kind =
                QueueKind::Unit(UnitType::Infantry)
        }),
        ("queue length", |s| {
            s.entities[1]
                .production_queue
                .as_mut()
                .unwrap()
                .items
                .clear()
        }),
        ("population cap", |s| s.players[0].population_cap += 5),
        ("age", |s| {
            s.players[0].current_age = AgeId::new("classical_age")
        }),
        ("techs", |s| s.players[0].researched_techs.clear()),
        ("hidden sim state", |s| s.sim_digest ^= 1),
        ("fighting", |s| {
            s.entities[0].combat = Some(CombatState {
                target: EntityId(9),
                strikes: 0,
                in_range: false,
            })
        }),
        ("assimilating", |s| s.entities[1].assimilating = Some(5)),
        ("trade route", |s| {
            s.entities[0].trade = Some(TradeState {
                home: EntityId(2),
                away: EntityId(9),
                heading_away: true,
            })
        }),
        ("defeated", |s| s.players[0].status = PlayerStatus::Defeated),
        ("capital", |s| s.players[0].capital = Some(EntityId(2))),
        ("land share", |s| s.players[0].land_share = 1),
        ("settled land", |s| s.players[0].settled_share = 1),
        ("countdown", |s| s.players[0].wins_at = Some(3_600)),
        ("Classic land", |s| {
            s.players[0].classic.land = shared::HoldClock::Paused(42)
        }),
        ("Classic wonders", |s| {
            s.players[0].classic.wonders = shared::HoldClock::Running(42)
        }),
        ("resigned", |s| s.players[0].resigned = true),
        ("trade roads", |s| {
            s.players[0].trade_roads = vec![(EntityId(2), EntityId(9))]
        }),
        ("loot", |s| s.players[0].looted.stone = 7),
        ("ruler", |s| {
            s.players[0].ruler = Some(Ruler {
                empire: EmpireId("british".into()),
                leader: LeaderId("elizabeth".into()),
            })
        }),
        ("rares", |s| s.players[0].rares.push(Rare::Salt)),
        ("goals", |s| s.players[0].goals.push("settlers".into())),
        ("another order waiting", |s| {
            s.waiting[0].orders.push(UnitOrder::Explore)
        }),
        ("where an order waiting goes", |s| {
            s.waiting[0].orders[0] = UnitOrder::AttackMove { x: 4.0, z: 8.5 }
        }),
        ("whose orders wait", |s| s.waiting[0].unit = EntityId(3)),
        ("a squadron", |s| s.entities[0].air = Some(flight())),
        ("an air base", |s| {
            s.entities[1].air_base = Some(AirBaseState {
                squadrons: 3,
                cover: None,
            })
        }),
    ];

    let base = full_snapshot();
    for (what, edit) in edits {
        let mut changed = base.clone();
        edit(&mut changed);
        assert_ne!(
            base.compute_hash(),
            changed.compute_hash(),
            "hash ignores {what}"
        );
    }
}

/// A squadron on its way to bomb something.
fn flight() -> AirState {
    AirState {
        base: Some(EntityId(2)),
        phase: AirPhase::Raiding,
        target: Some(EntityId(9)),
        place: Some([4.0, 5.0]),
        heading: [1.0, 0.0],
        ticks_left: 0,
        laden: true,
    }
}

/// And everything a snapshot says of a squadron and its base.
#[test]
fn hash_covers_every_field_of_a_flight() {
    type Edit = fn(&mut AirState);
    let edits: [(&str, Edit); 7] = [
        ("base", |air| air.base = None),
        ("phase", |air| air.phase = AirPhase::Returning),
        ("target", |air| air.target = None),
        ("place", |air| air.place = Some([4.0, 5.5])),
        ("heading", |air| air.heading = [0.0, 1.0]),
        ("ticks left", |air| air.ticks_left = 40),
        ("bombs", |air| air.laden = false),
    ];
    let hash = |air: AirState, base: AirBaseState| {
        let mut snapshot = full_snapshot();
        snapshot.entities[0].air = Some(air);
        snapshot.entities[1].air_base = Some(base);
        snapshot.compute_hash()
    };
    let base = AirBaseState {
        squadrons: 3,
        cover: Some([1.0, 2.0]),
    };
    let before = hash(flight(), base);
    for (what, edit) in edits {
        let mut air = flight();
        edit(&mut air);
        assert_ne!(before, hash(air, base), "hash ignores its {what}");
    }
    for (what, changed) in [
        (
            "room",
            AirBaseState {
                squadrons: 2,
                ..base
            },
        ),
        (
            "cover",
            AirBaseState {
                cover: None,
                ..base
            },
        ),
    ] {
        assert_ne!(
            before,
            hash(flight(), changed),
            "hash ignores a base's {what}"
        );
    }
}

/// The hash is part of committed replay files, so its value must not drift
/// between platforms or releases without the replays being regenerated.
#[test]
fn hash_value_is_pinned() {
    assert_eq!(WorldSnapshot::new(0).compute_hash(), EMPTY_SNAPSHOT_HASH);
}

const EMPTY_SNAPSHOT_HASH: u64 = 2061018944878692235;
