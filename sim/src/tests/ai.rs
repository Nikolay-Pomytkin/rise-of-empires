//! Skirmishes against computer opponents, run through the real runtime.

use super::with_usual_rivals;
use crate::systems::{AiProfile, Strategy};
use crate::*;
use shared::*;

fn start(opponents: u8, difficulty: AiDifficulty) -> SimRuntime {
    let setup = SkirmishSetup::against_ai(opponents, difficulty);
    SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0
}

/// A match on `map` against one opponent, who leads the French under Napoleon
/// and so plays as a Warmonger: for what asks a Warmonger's pace, or an army
/// the size of theirs.
fn against_napoleon(map: MapKind, difficulty: AiDifficulty) -> SimRuntime {
    let setup = SkirmishSetup {
        map,
        // The timing of the first lumber camp depends on this start.
        geography: Geography::Original,
        ..SkirmishSetup::against_ai(1, difficulty)
    };
    let napoleon = super::empires::ruler("french", "napoleon");
    SimRuntime::begin(20, 12345, &setup, Some(vec![None, Some(napoleon)])).0
}

fn run(runtime: &mut SimRuntime, ticks: u64) -> WorldSnapshot {
    for _ in 0..ticks {
        runtime.step();
    }
    runtime.get_snapshot().expect("snapshot").clone()
}

/// Soldiers on land `player` has.
fn army(snapshot: &WorldSnapshot, player: PlayerId) -> usize {
    snapshot
        .entities
        .iter()
        .filter(|e| e.owner == Some(player))
        .filter(|e| {
            matches!(e.entity_type, EntityType::Unit(unit)
                if unit.is_land_military())
        })
        .count()
}

fn count(snapshot: &WorldSnapshot, player: PlayerId, kind: EntityType) -> usize {
    snapshot
        .entities
        .iter()
        .filter(|entity| entity.owner == Some(player) && entity.entity_type == kind)
        .count()
}

fn player(snapshot: &WorldSnapshot, id: PlayerId) -> &PlayerSnapshot {
    snapshot
        .players
        .iter()
        .find(|player| player.id == id)
        .unwrap_or_else(|| panic!("missing player {}", id.0))
}

const TOWN_CENTER: EntityType = EntityType::Building(BuildingType::TownCenter);
const BARRACKS: EntityType = EntityType::Building(BuildingType::Barracks);
const CITIZEN: EntityType = EntityType::Unit(UnitType::Citizen);

#[test]
fn every_player_starts_with_the_same_base_at_their_own_start() {
    let mut runtime = start(MAX_AI_OPPONENTS, AiDifficulty::Medium);
    runtime.capture_snapshot();
    let snapshot = runtime.get_snapshot().unwrap().clone();
    let starts = runtime.map().starts().to_vec();

    assert_eq!(snapshot.players.len(), 8);
    assert_eq!(starts.len(), 8);
    for (seat, &(sx, sz)) in starts.iter().enumerate() {
        let id = PlayerId(seat as u8 + 1);
        assert_eq!(count(&snapshot, id, TOWN_CENTER), 1, "player {}", id.0);
        assert_eq!(count(&snapshot, id, CITIZEN), 3, "player {}", id.0);
        let town_center = snapshot
            .entities
            .iter()
            .find(|e| e.owner == Some(id) && e.entity_type == TOWN_CENTER)
            .unwrap();
        assert_eq!(
            (town_center.position[0], town_center.position[2]),
            (sx, sz),
            "player {}",
            id.0
        );
        let state = player(&snapshot, id);
        assert_eq!(state.population, 3);
        // The starting age's cap.
        assert_eq!(state.population_cap, 30);

        // Borders from the first tick, with a forest and stone inside them.
        assert_eq!(runtime.territory().owner_at(sx, sz), Some(id));
        let inside = |resource: ResourceType| {
            runtime
                .nodes()
                .iter()
                .filter(|node| node.resource == resource)
                .filter(|node| {
                    runtime
                        .territory()
                        .owner_at(node.position[0], node.position[2])
                        == Some(id)
                })
                .count()
        };
        assert!(inside(ResourceType::Wood) >= 3, "player {}", id.0);
        assert!(inside(ResourceType::Stone) >= 1, "player {}", id.0);
    }

    let opponents: Vec<u8> = runtime.ai_players().iter().map(|(id, _)| id.0).collect();
    assert_eq!(opponents, vec![2, 3, 4, 5, 6, 7, 8]);
    assert!(runtime
        .ai_players()
        .iter()
        .all(|(_, difficulty)| *difficulty == AiDifficulty::Medium));
}

#[test]
fn no_opponents_is_the_original_skirmish() {
    let (mut with_setup, layout) = SimRuntime::start_skirmish(20, 99, &SkirmishSetup::default());
    let mut original = SimRuntime::init(20, 99);
    let original_layout = original.bootstrap_skirmish();

    assert_eq!(layout.town_center, original_layout.town_center);
    assert_eq!(layout.citizens, original_layout.citizens);
    assert!(with_setup.ai_players().is_empty());
    assert_eq!(
        run(&mut with_setup, 50).compute_hash(),
        run(&mut original, 50).compute_hash()
    );
}

#[test]
fn opponents_build_an_economy_and_an_army() {
    let mut runtime = start(2, AiDifficulty::Medium);
    // Ten minutes: long enough for a medium opponent's opening, and just
    // before its first attack.
    let snapshot = run(&mut runtime, 12000);
    // Whoever has only just been trained gets work with the next decision.
    let soon = run(&mut runtime, 100);
    let idles = |world: &WorldSnapshot, id: EntityId| {
        let citizen = world.entities.iter().find(|e| e.id == id);
        citizen
            .and_then(|e| e.citizen.as_ref())
            .is_some_and(|c| c.activity == CitizenActivity::Idle)
    };

    for id in [PlayerId(2), PlayerId(3)] {
        let who = format!("player {}", id.0);
        // Each opponent has its own targets.
        let profile = runtime.ai_profile(id).expect("a computer player");
        let state = player(&snapshot, id);
        // More hands than it opened with, a fifth of its room or more (its
        // scouts eat what a citizen or two would have, and an age it has
        // only just reached makes room for ten more), and its first wave
        // ready.
        let citizens = count(&snapshot, id, CITIZEN) as u32;
        assert!(citizens > profile.citizens, "{who}: {citizens} citizens");
        assert!(
            citizens * 5 >= state.population_cap,
            "{who}: {citizens} citizens of {} people",
            state.population_cap
        );
        let soldiers = army(&snapshot, id) as u32;
        assert!(
            (profile.soldiers * 2 / 3..=profile.soldiers + 4).contains(&soldiers),
            "{who}: {soldiers} soldiers, {} at first",
            profile.soldiers
        );
        assert_eq!(count(&snapshot, id, BARRACKS), 1, "{who}");
        // A workplace for every resource.
        for kind in [
            BuildingType::Farm,
            BuildingType::LumberCamp,
            BuildingType::Mine,
        ] {
            assert!(
                count(&snapshot, id, EntityType::Building(kind)) >= 1,
                "{who}: {kind:?}"
            );
        }
        for entity in snapshot.entities.iter().filter(|e| e.owner == Some(id)) {
            // Every citizen has work: at a workplace, or building (by now
            // it may be raising a library to go up the ages).
            let idle = idles(&snapshot, entity.id) && idles(&soon, entity.id);
            assert!(!idle, "{who}: citizen {} has no work", entity.id.0);
        }
        // Nobody else yet: scholars, boats and caravans come with the ages.
        let others = state.population - citizens - soldiers;
        assert!(others <= 5, "{who}: {others} others");
    }
}

#[test]
fn opponents_improve_their_city_and_easy_ones_do_not() {
    let boosted = |difficulty, ticks| {
        let mut runtime = start(1, difficulty);
        let me = PlayerId(2);
        // Or the match may be won before it comes to that.
        stays_at_home(&mut runtime, me);
        let snapshot = run(&mut runtime, ticks);
        // A second city may now be earning its own improvements. Require
        // one of each in the capital and never two of a kind in any city.
        let capital = player(&snapshot, me).capital.unwrap();
        let has = |kind| {
            let mut cities = std::collections::BTreeSet::new();
            for e in snapshot
                .entities
                .iter()
                .filter(|e| e.owner == Some(me) && e.entity_type == EntityType::Building(kind))
            {
                let city = runtime
                    .territory()
                    .city_at(me, e.position[0], e.position[2])
                    .unwrap();
                assert!(
                    cities.insert(city.id),
                    "second {kind:?} in city {}",
                    city.id
                );
            }
            if difficulty == AiDifficulty::Easy {
                assert!(cities.is_empty());
            }
            cities.contains(&capital.0)
        };
        // (granaries, lumber mills, boost on each finished farm and lumber
        // camp in the capital: a foundation has none yet, and a second city
        // may still be waiting for its improvements)
        let in_the_capital = |e: &EntitySnapshot| {
            let (x, z) = (e.position[0], e.position[2]);
            let city = runtime.territory().city_at(me, x, z);
            city.is_some_and(|city| city.id == capital.0)
        };
        let boosts: Vec<(BuildingType, u32)> = snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(me) && e.construction.is_none())
            .filter(|e| in_the_capital(e))
            .filter_map(|e| match (e.entity_type, &e.workplace) {
                (
                    EntityType::Building(kind @ (BuildingType::Farm | BuildingType::LumberCamp)),
                    Some(workplace),
                ) => Some((kind, workplace.city_boost)),
                _ => None,
            })
            .collect();
        (
            has(BuildingType::Granary),
            has(BuildingType::LumberMill),
            boosts,
            player(&snapshot, me).researched_techs.clone(),
        )
    };

    // A medium opponent ends with one of each, once it has researched
    // Commerce I at a library to unlock them, and every farm and lumber camp
    // stands inside the city, so all of them get at least the extra quarter.
    // It researches upgrades there as it goes, each of which adds another.
    // Half an hour: most build the two by minute fifteen, a few much later.
    let (granaries, mills, boosts, researched) = boosted(AiDifficulty::Medium, 36000);
    assert!(
        researched.contains(&"commerce_1".to_owned()),
        "{researched:?}"
    );
    assert!(granaries && mills);
    assert!(!boosts.is_empty());
    for (kind, boost) in &boosts {
        assert!([25, 50, 75].contains(boost), "{kind:?} {boost}");
    }
    assert!(!researched.is_empty());
    assert!(
        boosts.iter().any(|(_, boost)| *boost >= 50),
        "{researched:?}"
    );

    // An easy one builds none and researches no upgrades for them (it does
    // research at its library, to go up the ages).
    let (granaries, mills, boosts, researched) = boosted(AiDifficulty::Easy, 24000);
    assert!(!granaries && !mills);
    assert!(boosts.iter().all(|(_, boost)| *boost == 0));
    assert!(
        researched
            .iter()
            .all(|id| ["granary", "lumber_mill", "smelter"]
                .iter()
                .all(|line| !id.starts_with(line))),
        "{researched:?}"
    );
}

#[test]
fn opponents_leave_the_human_player_alone() {
    let mut runtime = start(3, AiDifficulty::Hard);
    runtime.capture_snapshot();
    let before = runtime.get_snapshot().unwrap().clone();
    let after = run(&mut runtime, 1500);

    let me = PlayerId::PLAYER_1;
    assert_eq!(player(&after, me).resources, player(&before, me).resources);
    for entity in before.entities.iter().filter(|e| e.owner == Some(me)) {
        let now = after
            .entities
            .iter()
            .find(|e| e.id == entity.id)
            .expect("the human's entities are still there");
        assert_eq!(now.position, entity.position);
        assert_eq!(now.health, entity.health);
    }
    assert_eq!(count(&after, me, CITIZEN), 3);
    assert_eq!(count(&after, me, TOWN_CENTER), 1);
    let buildings = after
        .entities
        .iter()
        .filter(|e| e.owner == Some(me) && matches!(e.entity_type, EntityType::Building(_)))
        .count();
    assert_eq!(buildings, 1);
}

#[test]
fn harder_opponents_get_further() {
    // A minute and a half in, before the first lumber camp takes food that
    // would otherwise train citizens (and an empire's extra wood at the
    // start lets a medium opponent catch up for a while): each level has
    // trained up to its own pace.
    let strength = |difficulty| {
        let mut runtime = against_napoleon(MapKind::default(), difficulty);
        let snapshot = run(&mut runtime, 1800);
        player(&snapshot, PlayerId(2)).population
    };
    let (easy, medium, hard) = (
        strength(AiDifficulty::Easy),
        strength(AiDifficulty::Medium),
        strength(AiDifficulty::Hard),
    );
    assert!(easy < medium, "easy {easy}, medium {medium}");
    assert!(medium < hard, "medium {medium}, hard {hard}");
}

#[test]
fn hard_opponents_expand_past_the_first_town_center() {
    let mut runtime = start(1, AiDifficulty::Hard);
    // Twenty minutes: the army is at strength after about seven, then Town
    // Charters and, once Commerce I unlocks them, its city's improvements,
    // and a second city goes up at about seventeen.
    let snapshot = run(&mut runtime, 24000);
    let me = PlayerId(2);
    assert!(count(&snapshot, me, TOWN_CENTER) >= 2);
    let state = player(&snapshot, me);
    // Town centers found cities; the cap comes from the age, and from the
    // Military research (the first level unlocks its stable).
    assert!(state.researched_techs.contains(&"military_1".to_owned()));
    let data = crate::data::GameData::embedded();
    let age_cap = data
        .tech_tree
        .get_age(&state.current_age.0)
        .unwrap()
        .population_cap;
    let military = state
        .researched_techs
        .iter()
        .filter(|id| id.starts_with("military_"))
        .count() as u32;
    assert_eq!(state.population_cap, age_cap + 10 * military);
    assert!(state.population > 10, "population {}", state.population);
}

#[test]
fn matches_against_opponents_replay_exactly() {
    let hashes = |difficulty| {
        let mut runtime = start(MAX_AI_OPPONENTS, difficulty);
        let mut hashes = Vec::new();
        for _ in 0..6 {
            hashes.push(run(&mut runtime, 200).compute_hash());
        }
        hashes
    };
    let first = hashes(AiDifficulty::Hard);
    assert_eq!(first, hashes(AiDifficulty::Hard));
    assert_ne!(first, hashes(AiDifficulty::Easy));
}

#[test]
fn opponent_commands_are_stamped_in_time_and_obey_the_rules() {
    let mut runtime = start(MAX_AI_OPPONENTS, AiDifficulty::Hard);
    let snapshot = run(&mut runtime, 4000);

    // A command stamped for a tick that has already run is dropped.
    assert_eq!(
        runtime
            .world_mut()
            .resource::<CommandBuffer>()
            .dropped_late(),
        0
    );

    for state in &snapshot.players {
        assert!(state.population <= state.population_cap);
    }

    // Every building stands where the placement rules allow: on land, inside
    // its owner's borders, clear of everything else, by its resource.
    let occupants: Vec<(EntityId, Occupant)> = super::everything(&runtime)
        .iter()
        .filter_map(|e| {
            let (size, kind) = match e.entity_type {
                EntityType::Building(kind) => (
                    runtime.building_def(kind)?.footprint,
                    OccupantKind::Building(kind),
                ),
                EntityType::ResourceNode(resource) => {
                    (resource.footprint(), OccupantKind::Resource(resource))
                }
                EntityType::Unit(_) => return None,
            };
            Some((
                e.id,
                Occupant {
                    x: e.position[0],
                    z: e.position[2],
                    size,
                    kind,
                    owner: e
                        .owner
                        .filter(|_| matches!(kind, OccupantKind::Building(_))),
                    // As when it was laid: the trees a camp claims were free.
                    claimed: false,
                },
            ))
        })
        .collect();
    // No tree is cut by two camps, and no camp has more workers than trees.
    let mut trees = std::collections::BTreeSet::new();
    for workplace in snapshot
        .entities
        .iter()
        .filter_map(|e| e.workplace.as_ref())
    {
        assert!(workplace.workers <= workplace.slots);
        for node in &workplace.nodes {
            assert!(trees.insert(*node), "tree {} claimed twice", node.0);
        }
    }
    let mut built = 0;
    for entity in &snapshot.entities {
        let (EntityType::Building(kind), Some(owner)) = (entity.entity_type, entity.owner) else {
            continue;
        };
        let others: Vec<Occupant> = occupants
            .iter()
            .filter(|(id, _)| *id != entity.id)
            .map(|(_, occupant)| *occupant)
            .collect();
        assert_eq!(
            check_site(
                runtime.map(),
                runtime.territory(),
                owner,
                runtime.building_def(kind).unwrap(),
                nearest_grid_step(entity.position[0]),
                nearest_grid_step(entity.position[2]),
                &others
            ),
            Ok(()),
            "{kind:?} {} of player {}",
            entity.id.0,
            owner.0
        );
        built += 1;
    }
    // The eight town centers, and at least a farm, camp and mine per opponent.
    assert!(built >= 8 + 7 * 3, "{built} buildings");

    // Units stay on land (no one has a dockyard), and nobody has wandered
    // into foreign borders.
    for entity in &snapshot.entities {
        let (x, z) = (entity.position[0], entity.position[2]);
        assert!(
            runtime.map().is_land(x, z),
            "entity {} is in the water",
            entity.id.0
        );
        if let (EntityType::Unit(_), Some((current, max))) = (entity.entity_type, entity.health) {
            assert_eq!(current, max, "unit {} has taken attrition", entity.id.0);
        }
    }
}

#[test]
fn opponent_state_is_part_of_the_hash() {
    let mut easy = start(1, AiDifficulty::Easy);
    let mut hard = start(1, AiDifficulty::Hard);
    easy.capture_snapshot();
    hard.capture_snapshot();
    // Nothing has happened yet; only the opponent's difficulty differs.
    assert_ne!(
        easy.get_snapshot().unwrap().compute_hash(),
        hard.get_snapshot().unwrap().compute_hash()
    );
}

#[test]
fn opponents_at_one_level_pull_apart() {
    let mut runtime = start(MAX_AI_OPPONENTS, AiDifficulty::Hard);
    let opponents: Vec<PlayerId> = (2..=8).map(PlayerId).collect();

    // Each has its own temperament, within what hard means.
    let plain = AiProfile::for_difficulty(AiDifficulty::Hard);
    let profiles: Vec<AiProfile> = opponents
        .iter()
        .map(|id| runtime.ai_profile(*id).expect("a computer player"))
        .collect();
    for (i, profile) in profiles.iter().enumerate() {
        assert!(profile.expands && profile.improves);
        assert!(profile.citizens >= plain.citizens);
        for other in &profiles[..i] {
            assert_ne!(profile, other);
        }
    }
    assert_eq!(runtime.ai_profile(PlayerId::PLAYER_1), None);

    // Three minutes in they are no longer level: how many people, how much
    // in store and how much coming in differ from one empire to the next.
    let snapshot = run(&mut runtime, 3600);
    let total = |bundle: &ResourceBundle| bundle.food + bundle.wood + bundle.stone;
    let mut sizes: Vec<(u32, u32, u32)> = opponents
        .iter()
        .map(|id| {
            let state = player(&snapshot, *id);
            (
                state.population,
                total(&state.income),
                total(&state.resources),
            )
        })
        .collect();
    sizes.sort_unstable();
    sizes.dedup();
    // Two may still happen to match; most do not.
    assert!(sizes.len() >= 5, "only {} differ: {sizes:?}", sizes.len());
    let incomes: Vec<u32> = sizes.iter().map(|size| size.1).collect();
    assert!(
        incomes.iter().max() > incomes.iter().min(),
        "everyone earns {incomes:?}"
    );
}

#[test]
fn opponents_play_in_the_style_of_whom_they_lead() {
    let empires = load_empire_data();
    // What the opponents play, which is what a client works out from what
    // every player is sent.
    let styles_in = |mut runtime: SimRuntime, seed| -> Vec<Strategy> {
        runtime.capture_snapshot();
        let players = &runtime.get_snapshot().unwrap().players;
        let opponents = runtime.ai_players();
        let led: Vec<_> = opponents
            .iter()
            .map(|&(id, level)| (level, players[usize::from(id.0) - 1].ruler.as_ref()))
            .collect();
        assert!(led.iter().all(|(_, ruler)| ruler.is_some()));
        let styles = Strategy::of_opponents(&led, seed, &empires);
        for ((id, _), style) in opponents.iter().zip(&styles) {
            assert_eq!(runtime.ai_profile(*id).unwrap().strategy, *style);
        }
        styles
    };
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..12 {
        for level in [AiDifficulty::Easy, AiDifficulty::Medium, AiDifficulty::Hard] {
            let setup = SkirmishSetup {
                extra_humans: 1,
                ..SkirmishSetup::against_ai(1 + seed as u8 % 6, level)
            };
            let runtime = SimRuntime::start_match(20, seed, &setup).0;
            for style in styles_in(runtime, seed) {
                assert_eq!(style == Strategy::Balanced, level == AiDifficulty::Easy);
                seen.insert(style.label());
            }
        }
    }
    assert_eq!(seen.len(), 5, "{seen:?}");

    // Beside Napoleon, Nobunaga can't be the Warmonger too, and nothing he
    // has speaks for another style: the match's seed decides.
    let setup = SkirmishSetup::against_ai(2, AiDifficulty::Hard);
    let ruler = super::empires::ruler;
    let led = vec![
        None,
        Some(ruler("french", "napoleon")),
        Some(ruler("japanese", "nobunaga")),
    ];
    let nobunagas: std::collections::BTreeSet<&str> = (0..12)
        .map(|seed| {
            let runtime = SimRuntime::begin(20, seed, &setup, Some(led.clone())).0;
            let styles = styles_in(runtime, seed);
            assert_eq!(styles[0], Strategy::Warmonger);
            styles[1].label()
        })
        .collect();
    assert!(nobunagas.len() > 1, "{nobunagas:?}");
}

#[test]
fn a_builder_whose_path_clips_a_corner_still_gets_there() {
    // In this match an opponent's barracks builder was planned a straight
    // line that just clips a blocked corner. Its step was refused, it asked
    // for a new path and was given the same one, every tick for the rest of
    // the match: the barracks never went up and the opponent never had an
    // army.
    let setup = SkirmishSetup {
        map: MapKind::NorthSouth,
        ..SkirmishSetup::against_ai(MAX_AI_OPPONENTS, AiDifficulty::Hard)
    };
    let mut runtime =
        SimRuntime::start_skirmish(20, 3503074255122127410, &with_usual_rivals(setup)).0;
    let snapshot = run(&mut runtime, 12000);
    for id in (2..=8).map(PlayerId) {
        // A player knocked out early has nothing left, and one may have
        // lost its barracks in battle or taken a rival's: what matters is
        // that it had one, so trained soldiers (some may have fallen since).
        if player(&snapshot, id).status != PlayerStatus::Playing {
            continue;
        }
        let trained: u32 = [
            UnitType::Infantry,
            UnitType::Archer,
            UnitType::Cavalry,
            UnitType::MountedArcher,
        ]
        .iter()
        .map(|unit| player(&snapshot, id).ordered(*unit))
        .sum();
        assert!(trained > 0, "player {}", id.0);
    }
}

/// Have `opponent` never set out against anyone.
fn stays_at_home(runtime: &mut SimRuntime, opponent: PlayerId) {
    runtime
        .world_mut()
        .resource_mut::<crate::systems::AiPlayers>()
        .profile_mut(opponent)
        .expect("a computer opponent")
        .first_attack = u64::MAX;
}

#[test]
fn medium_opponents_go_up_an_age_and_raise_a_wonder() {
    // One opponent that never attacks, against a player who does nothing:
    // it would win the match before it came to a wonder.
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Medium)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0;
    stays_at_home(&mut runtime, PlayerId(2));
    // Forty minutes at most: it goes up the ages and, with its realm
    // seen to, lays a wonder it can gather for (on open land, with no fish to
    // net for it, one with gold in its price only once it has a market to
    // sell at).
    let data = crate::data::GameData::embedded();
    for _ in 0..40 {
        let snapshot = run(&mut runtime, 1200);
        let wonder = snapshot.entities.iter().find(|e| match e.entity_type {
            EntityType::Building(kind) => data
                .building_defs
                .for_type(kind)
                .is_some_and(|def| def.is_wonder()),
            _ => false,
        });
        if let Some(found) = wonder {
            let owner = found.owner.expect("an owner");
            let age = &player(&snapshot, owner).current_age.0;
            assert_ne!(age, data.tech_tree.first_age().id.as_str());
            let EntityType::Building(kind) = found.entity_type else {
                unreachable!("a wonder is a building");
            };
            let gold = data.building_defs.for_type(kind).unwrap().cost.gold;
            let market = EntityType::Building(BuildingType::Market);
            assert!(gold == 0 || count(&snapshot, owner, market) > 0, "{kind:?}");
            return;
        }
    }
    panic!("no wonder in forty minutes");
}

#[test]
fn hard_opponents_raise_a_temple_and_research_there() {
    let setup = SkirmishSetup {
        map: MapKind::Open,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0;
    let opponent = PlayerId(2);
    for _ in 0..50 {
        let snapshot = run(&mut runtime, 1200);
        let temples = count(
            &snapshot,
            opponent,
            EntityType::Building(BuildingType::Temple),
        );
        let researched = &player(&snapshot, opponent).researched_techs;
        if temples > 0
            && researched
                .iter()
                .any(|id| id.starts_with("religion") || id.starts_with("taxation"))
        {
            return;
        }
    }
    panic!("no temple, or no research at it, in fifty minutes");
}

#[test]
fn an_opponent_across_the_sea_rows_its_army_over() {
    // An islands map: to go to war it builds a dockyard, then sends the
    // army across together. They row, and some of them come ashore on
    // player 1's island, where nobody defends.
    let setup = SkirmishSetup {
        map: MapKind::Islands,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 7, &with_usual_rivals(setup)).0;
    let ai = PlayerId(2);
    let regions = runtime.map().land_regions();
    let home = runtime.map().starts()[0];
    let ours = regions.at(home.0, home.1);
    let (mut rowing, mut landed) = (false, false);
    // Often enough that a soldier rowing across a narrow channel is seen
    // on the water, not only before and after.
    while runtime.current_tick() < 45 * 1200 && !(rowing && landed) {
        for _ in 0..10 {
            runtime.step();
        }
        let snapshot = runtime.get_snapshot().expect("snapshot");
        let mine = |e: &&EntitySnapshot| e.owner == Some(ai);
        for e in
            snapshot.entities.iter().filter(mine).filter(
                |e| matches!(e.entity_type, EntityType::Unit(unit) if unit.is_land_military()),
            )
        {
            let (x, z) = (e.position[0], e.position[2]);
            rowing |= !runtime.map().is_land(x, z);
            landed |= regions.at(x, z) == ours;
        }
    }
    assert!(rowing, "its soldiers rowed across");
    assert!(landed, "and came ashore on player 1's island");
}

#[test]
fn where_nobody_needs_the_sea_fleets_change_nothing() {
    // The same match order for order, whether its opponents may keep a
    // fleet or not: everyone can walk to everyone, so nobody builds a ship.
    for (map, opponents) in [
        (MapKind::Riverlands, 2),
        (MapKind::InlandSea, 3),
        (MapKind::TwinBays, 2),
    ] {
        let play = |fleets: bool| -> Vec<u64> {
            let setup = SkirmishSetup {
                map,
                ..SkirmishSetup::against_ai(opponents, AiDifficulty::Hard)
            };
            let mut runtime = SimRuntime::start_skirmish(20, 12345, &setup).0;
            let world = runtime.world_mut();
            let mut ai = world.resource_mut::<crate::systems::AiPlayers>();
            for seat in 2..2 + opponents {
                let profile = ai.profile_mut(PlayerId(seat)).expect("an opponent");
                assert!(profile.warships > 0);
                if !fleets {
                    profile.warships = 0;
                }
            }
            (0..16)
                .map(|_| run(&mut runtime, 1200).compute_hash())
                .collect()
        };
        assert_eq!(play(true), play(false), "{map:?}");
    }
}

#[test]
fn an_opponent_finds_its_rival_before_it_goes_to_war() {
    // On one land with a player who does nothing. It begins knowing nothing
    // of them: a scout of its comes upon their land, and its army doesn't
    // leave home before.
    let setup = SkirmishSetup {
        map: MapKind::Riverlands,
        // Keep the scout's known route and the time limit for that journey.
        geography: Geography::Original,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0;
    let opponent = PlayerId(2);
    let [ours, theirs] = runtime.map().starts()[..] else {
        panic!("a start for each");
    };
    let reach = BORDER_RADIUS as i32 - 1;
    let tiles = (-reach..=reach).flat_map(|z| (-reach..=reach).map(move |x| (x, z)));
    let land: Vec<(i32, i32)> = tiles
        .filter(|(x, z)| x * x + z * z <= reach * reach)
        .map(|(x, z)| (ours.0 as i32 + x, ours.1 as i32 + z))
        .collect();
    let mut found = false;
    loop {
        let snapshot = run(&mut runtime, 20);
        assert!(snapshot.tick < 15 * 1200, "at peace for 15 minutes");
        let far = |e: &EntitySnapshot, from: (f32, f32)| {
            distance(e.position[0], e.position[2], from.0, from.1)
        };
        let mine = snapshot
            .entities
            .iter()
            .filter(|e| e.owner == Some(opponent));
        let units = mine.filter_map(|e| match e.entity_type {
            EntityType::Unit(unit) => Some((unit, e)),
            _ => None,
        });
        let (scouts, others): (Vec<_>, Vec<_>) =
            units.partition(|(unit, _)| *unit == UnitType::Scout);
        if !found && land.iter().any(|&(x, z)| runtime.has_seen(opponent, x, z)) {
            found = true;
            assert!(scouts.iter().any(|(_, e)| far(e, ours) < 40.0));
        }
        let marching = others
            .iter()
            .filter(|(unit, e)| unit.is_land_military() && far(e, theirs) > 60.0);
        if marching.count() >= 2 {
            assert!(found, "it set out for a city it had not found");
            break;
        }
    }
}

#[test]
fn a_hard_opponent_left_in_peace_wins_a_wonders_match_by_its_wonders() {
    // One hard opponent that never attacks, against a player who does
    // nothing: the match can only end by wonders. (On this seed its caravans'
    // way out of the market turns on a woodcutter's spot, which used to hold
    // them there, and it without gold, for good.)
    let setup = SkirmishSetup {
        map: MapKind::Open,
        victory: VictoryCondition::Wonders,
        ..SkirmishSetup::against_ai(1, AiDifficulty::Hard)
    };
    let mut runtime = SimRuntime::start_skirmish(20, 12345, &with_usual_rivals(setup)).0;
    let (human, opponent) = (PlayerId(1), PlayerId(2));
    stays_at_home(&mut runtime, opponent);
    let data = crate::data::GameData::embedded();
    let wonders = |snapshot: &WorldSnapshot| {
        crate::data::wonders_held(&snapshot.entities, opponent, &data).len() as u32
    };
    let mut most = 0;
    for _minute in 1..=120 {
        let snapshot = run(&mut runtime, 1200);
        most = most.max(wonders(&snapshot));
        if player(&snapshot, opponent).status == PlayerStatus::Won {
            // By its wonders, a city of its own for each.
            assert!(wonders(&snapshot) >= WONDERS_TO_WIN);
            assert!(count(&snapshot, opponent, TOWN_CENTER) >= WONDERS_TO_WIN as usize);
            assert_eq!(player(&snapshot, human).status, PlayerStatus::Defeated);
            return;
        }
        assert_eq!(player(&snapshot, human).status, PlayerStatus::Playing);
    }
    panic!("no win in two hours: {most} wonders at most");
}

#[test]
fn even_easy_can_settle_a_port_from_an_inland_start() {
    for map in [MapKind::Islands, MapKind::EastWest, MapKind::NorthSouth] {
        let setup = SkirmishSetup {
            map,
            opening: Opening::Inland,
            ..SkirmishSetup::against_ai(1, AiDifficulty::Easy)
        };
        let mut runtime = SimRuntime::start_skirmish(20, 7, &with_usual_rivals(setup)).0;
        let ai = PlayerId(2);
        let mut reached = false;
        for _ in 0..30 {
            let snapshot = run(&mut runtime, 1200);
            if count(&snapshot, ai, EntityType::Building(BuildingType::Dockyard)) > 0 {
                assert_eq!(count(&snapshot, ai, TOWN_CENTER), 2);
                reached = true;
                break;
            }
        }
        assert!(reached, "{map:?}: no port after 30 minutes");
    }
}

#[test]
fn an_army_gets_into_a_walled_town_by_one_piece_of_the_wall() {
    // Eight soldiers before the walls round player 1's town. One of them
    // needs a minute for a piece, all together a few seconds, and there is
    // more of the wall on either side of the gap to hack at.
    for level in [AiDifficulty::Easy, AiDifficulty::Medium, AiDifficulty::Hard] {
        let setup = SkirmishSetup {
            map: MapKind::Open,
            ..SkirmishSetup::against_ai(1, level)
        };
        let mut runtime = SimRuntime::start_skirmish(20, 12345, &setup).0;
        let (us, them) = (PlayerId(1), PlayerId(2));
        run(&mut runtime, 1);
        let home = runtime.map().starts()[0];
        let far = |x: f32, z: f32| distance(x, z, home.0, home.1);
        let wall = runtime.building_def(BuildingType::Wall).expect("walls");
        let wall = wall.clone();
        let tiles = (-30..=30).flat_map(|z| (-30..=30).map(move |x| (x, z)));
        let ring: Vec<(i32, i32)> = tiles
            .map(|(x, z)| (home.0 as i32 + x, home.1 as i32 + z))
            .filter(|&(x, z)| walls::on_border(runtime.map(), runtime.territory(), us, x, z))
            .collect();
        for &(x, z) in &ring {
            super::spawn_finished(&mut runtime, &wall, us, (x as f32, z as f32));
        }
        let foes = runtime.map().starts()[1];
        let way = 27. / far(foes.0, foes.1);
        let before = |from: f32, to: f32| from + (to - from) * way;
        let (x, z) = (before(home.0, foes.0), before(home.1, foes.1));
        let army: Vec<EntityId> = (0..8)
            .map(|i| {
                let at = (x + (i % 3) as f32, z + (i / 3) as f32);
                super::spawn_unit_at(&mut runtime, UnitType::Infantry, them, at)
            })
            .collect();
        let mut opponents = runtime
            .world_mut()
            .resource_mut::<crate::systems::AiPlayers>();
        let profile = opponents.profile_mut(them).expect("a computer opponent");
        (profile.first_attack, profile.soldiers) = (0, 4);

        let snapshot = run(&mut runtime, 35 * 20);
        let left = count(&snapshot, us, EntityType::Building(BuildingType::Wall));
        assert_eq!(left, ring.len() - 1, "{level:?}");
        let soldiers = snapshot.entities.iter().filter(|e| army.contains(&e.id));
        let there = soldiers.filter(|e| far(e.position[0], e.position[2]) < 8.);
        assert!(there.count() >= 6, "{level:?} is still outside");
    }
}

#[test]
fn an_opponent_mends_its_town_after_a_raid() {
    let mut runtime = start(1, AiDifficulty::Medium);
    let opponent = PlayerId(2);
    let before = run(&mut runtime, 5 * 1200);
    let town = player(&before, opponent).capital.expect("a capital");
    let camp = before
        .entities
        .iter()
        .find(|e| {
            e.owner == Some(opponent)
                && e.entity_type == EntityType::Building(BuildingType::LumberCamp)
        })
        .expect("a lumber camp")
        .id;
    // Raiders came and went, and left both half in ruins.
    let world = runtime.world_mut();
    let mut buildings = world.query::<(&components::SimEntity, &mut components::Health)>();
    for (sim, mut health) in buildings.iter_mut(world) {
        if sim.id == town || sim.id == camp {
            health.current = health.max / 2;
        }
    }
    let after = run(&mut runtime, 2 * 1200);
    for id in [town, camp] {
        let building = after.entities.iter().find(|e| e.id == id);
        let (now, whole) = building.and_then(|e| e.health).expect("still standing");
        assert_eq!(now, whole, "{id:?}");
    }
    // And whoever mended them is at work again.
    let idle = after
        .entities
        .iter()
        .filter(|e| e.owner == Some(opponent))
        .filter(|e| {
            e.citizen
                .as_ref()
                .is_some_and(|c| c.activity == CitizenActivity::Idle)
        })
        .count();
    assert!(idle <= 1, "{idle} idle");
}

#[test]
fn a_hard_opponent_is_a_threat_in_the_later_ages_too() {
    // Left in peace on open land, to see what it makes of it: well up the
    // ages in half an hour, with an army that has kept pace with its
    // population cap, engines among it, and little lying idle in its stores.
    let mut runtime = against_napoleon(MapKind::Open, AiDifficulty::Hard);
    let opponent = PlayerId(2);
    stays_at_home(&mut runtime, opponent);
    let snapshot = run(&mut runtime, 30 * 1200);
    let state = player(&snapshot, opponent);
    let data = crate::data::GameData::embedded();
    let age = data.tech_tree.get_age(&state.current_age.0).unwrap().order;
    assert!(age >= 5, "in the {}th age", age);
    let units = |kinds: &[UnitType]| -> usize {
        let count_of = |kind: &UnitType| count(&snapshot, opponent, EntityType::Unit(*kind));
        kinds.iter().map(count_of).sum()
    };
    let engines = units(&[UnitType::Catapult, UnitType::Trebuchet]);
    assert!(engines > 0, "no siege engines");
    // A fifth of them at least. (It is still raising the army its cap in
    // this age has room for, and has some more or fewer from map to map.)
    let soldiers = army(&snapshot, opponent) - engines;
    let cap = state.population_cap as usize;
    assert!(soldiers * 5 >= cap, "{soldiers} soldiers of {cap} people");
    let citizens = units(&[UnitType::Citizen]);
    assert!(citizens >= 40, "{citizens} citizens");
    let upgraded = |id: &String| {
        ["infantry", "archer", "cavalry"]
            .iter()
            .any(|l| id.starts_with(l))
    };
    assert!(state.researched_techs.iter().any(upgraded));
}
