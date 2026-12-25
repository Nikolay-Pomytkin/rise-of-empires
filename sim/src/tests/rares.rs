//! Rare resources: sites by every start and over the map, merchants who
//! camp at them, and what holding one gives.

use super::combat::{entity, order, until};
use super::economy::{me, rich_runtime, step, ME};
use super::spawn_unit_at;
use crate::*;
use shared::*;

/// The sites revealed in the first age, nearest player 1's start first.
fn first_age_sites(runtime: &SimRuntime) -> Vec<MapRare> {
    let data = GameData::embedded();
    let start = runtime.map().starts()[0];
    let mut sites: Vec<MapRare> = runtime
        .rares()
        .iter()
        .copied()
        .filter(|site| crate::systems::revealed(&data, "ancient_age", site.rare))
        .collect();
    sites.sort_by_key(|site| {
        let (x, z) = site.at();
        (shared::distance(x, z, start.0, start.1) * 100.0) as u32
    });
    sites
}

fn exploit(runtime: &mut SimRuntime, merchants: &[EntityId], site: EntityId) {
    order(
        runtime,
        ME,
        GameCommand::Exploit {
            merchants: merchants.to_vec(),
            site,
        },
    );
}

fn camp(runtime: &SimRuntime, merchant: EntityId) -> Option<MerchantState> {
    entity(runtime, merchant).and_then(|e| e.merchant)
}

#[test]
fn every_start_has_rares_near_it_and_the_map_has_more() {
    let (runtime, _) = rich_runtime(12345);
    let data = GameData::embedded();
    let sites = runtime.rares();
    assert!(sites.windows(2).all(|pair| pair[0].id < pair[1].id));
    for &(sx, sz) in runtime.map().starts() {
        let near: Vec<&MapRare> = sites
            .iter()
            .filter(|site| shared::distance(site.at().0, site.at().1, sx, sz) <= 20.0)
            .collect();
        assert!(near.len() >= 2, "{near:?}");
        assert!(near
            .iter()
            .any(|site| crate::systems::revealed(&data, "ancient_age", site.rare)));
    }
    assert!(sites.len() > runtime.map().starts().len() * 2);
    // On land, clear of every resource node.
    for site in sites {
        let (x, z) = site.at();
        assert!(runtime.map().is_land(x, z));
        for node in runtime.nodes() {
            let d = shared::distance(x, z, node.position[0], node.position[2]);
            assert!(d >= 4.0, "{site:?} {node:?}");
        }
    }
    // The same match, the same sites.
    let (again, _) = rich_runtime(12345);
    assert_eq!(again.rares(), runtime.rares());
}

#[test]
fn a_merchant_camps_at_a_rare_and_its_owner_holds_it_until_it_leaves() {
    let (mut runtime, _) = rich_runtime(12345);
    let site = first_age_sites(&runtime)[0];
    let (x, z) = site.at();
    let merchant = spawn_unit_at(&mut runtime, UnitType::Merchant, ME, (x + 4.0, z));
    step(&mut runtime, 1);
    exploit(&mut runtime, &[merchant], site.id);
    assert_eq!(camp(&runtime, merchant).map(|c| c.site), Some(site.id));
    let ticks = (shared::DEPLOY_SECONDS + 10) * 20;
    until(&mut runtime, ticks, |runtime| {
        camp(runtime, merchant).is_some_and(|c| c.deployed)
    });
    // Beside the site, and its owner holds the rare.
    let [mx, _, mz] = entity(&runtime, merchant).unwrap().position;
    assert!(shared::distance(mx, mz, x, z) < shared::SPOT_REACH + 0.7);
    step(&mut runtime, 2);
    assert_eq!(me(&runtime).rares, vec![site.rare]);

    // It brings in its rare's resource.
    let def = GameData::embedded().rares.get(site.rare).unwrap().clone();
    runtime
        .sim_world_mut()
        .get_player_mut(ME)
        .unwrap()
        .resources = ResourceBundle::ZERO;
    step(&mut runtime, 20 * 60);
    let got = me(&runtime).resources.get(def.resource);
    assert!(got >= def.per_minute - 1, "{got} of {}", def.per_minute);

    // Sent elsewhere, it packs up, and the rare goes.
    order(
        &mut runtime,
        ME,
        GameCommand::Move {
            entities: vec![merchant],
            target_x: x + 8.0,
            target_z: z,
            facing: None,
        },
    );
    step(&mut runtime, 2);
    assert_eq!(camp(&runtime, merchant), None);
    assert!(me(&runtime).rares.is_empty());
}

#[test]
fn a_site_accepts_one_merchant_per_empire_even_while_the_first_is_walking() {
    let (mut runtime, _) = rich_runtime(12345);
    let site = first_age_sites(&runtime)[0];
    let (x, z) = site.at();
    let a = spawn_unit_at(&mut runtime, UnitType::Merchant, ME, (x + 4., z));
    let b = spawn_unit_at(&mut runtime, UnitType::Merchant, ME, (x + 4., z + 1.));
    let send = |merchants| GameCommand::Exploit {
        merchants,
        site: site.id,
    };
    runtime.enqueue_commands(vec![
        StampedCommand::new(1, ME, 1, send(vec![a, b])),
        StampedCommand::new(1, ME, 2, send(vec![b])),
    ]);
    step(&mut runtime, 1);
    let first = camp(&runtime, a).unwrap();
    assert_eq!(first.site, site.id);
    assert!(!first.deployed);
    assert_eq!(camp(&runtime, b), None);

    order(&mut runtime, ME, send(vec![b]).queued());
    step(&mut runtime, 2);
    assert_eq!(camp(&runtime, b), None);

    let tick = runtime.current_tick() + 1;
    runtime.enqueue_commands(vec![
        StampedCommand::new(tick, ME, 1, GameCommand::Delete { entities: vec![a] }),
        StampedCommand::new(tick, ME, 2, send(vec![b])),
    ]);
    step(&mut runtime, 1);
    assert_eq!(camp(&runtime, b).unwrap().site, site.id);
}

#[test]
fn a_group_order_redirects_only_one_merchant_and_leaves_the_others_queue_alone() {
    let (mut runtime, _) = rich_runtime(12345);
    let sites = first_age_sites(&runtime);
    let (one, two) = (sites[0], sites[1]);
    let a = spawn_unit_at(
        &mut runtime,
        UnitType::Merchant,
        ME,
        shared::spot(one.at(), 0),
    );
    let b = spawn_unit_at(
        &mut runtime,
        UnitType::Merchant,
        ME,
        shared::spot(two.at(), 0),
    );
    let send = |merchants, site| GameCommand::Exploit { merchants, site };
    runtime.enqueue_commands(vec![
        StampedCommand::new(1, ME, 1, send(vec![b, a], two.id).queued()),
        StampedCommand::new(1, ME, 2, send(vec![a, b], one.id)),
    ]);
    step(&mut runtime, 1);
    let snapshot = runtime.get_snapshot().unwrap();
    assert_eq!(snapshot.waiting_for(b), &[UnitOrder::Exploit(two.id)]);
    assert!(snapshot.waiting_for(a).is_empty());
    step(&mut runtime, 1);
    assert_eq!(camp(&runtime, a).unwrap().site, one.id);
    assert_eq!(camp(&runtime, b).unwrap().site, two.id);
}

#[test]
fn four_different_empires_can_share_a_site_but_the_fifth_must_wait() {
    let setup = SkirmishSetup {
        extra_humans: 4,
        map: MapKind::Open,
        ..Default::default()
    };
    let (mut runtime, _) = SimRuntime::start_match(20, 4242, &setup);
    let site = first_age_sites(&runtime)[0];
    let mut campers = Vec::new();
    for i in 0..=shared::MERCHANT_SPOTS {
        let player = PlayerId(i as u8 + 1);
        let at = shared::spot(site.at(), i % shared::MERCHANT_SPOTS);
        let unit = spawn_unit_at(&mut runtime, UnitType::Merchant, player, at);
        order(
            &mut runtime,
            player,
            GameCommand::Exploit {
                merchants: vec![unit],
                site: site.id,
            },
        );
        if i < shared::MERCHANT_SPOTS {
            campers.push(unit);
        } else {
            assert_eq!(camp(&runtime, unit), None);
        }
    }
    assert!(campers
        .iter()
        .all(|&id| camp(&runtime, id).is_some_and(|m| m.site == site.id)));
}

#[test]
fn a_camped_merchant_sent_to_a_site_we_already_work_keeps_its_camp() {
    let (mut runtime, _) = rich_runtime(12345);
    let sites = first_age_sites(&runtime);
    let (here, other) = (sites[0], sites[1]);
    let first = spawn_unit_at(
        &mut runtime,
        UnitType::Merchant,
        ME,
        shared::spot(here.at(), 0),
    );
    let second = spawn_unit_at(
        &mut runtime,
        UnitType::Merchant,
        ME,
        shared::spot(other.at(), 0),
    );
    step(&mut runtime, 1);
    exploit(&mut runtime, &[first], here.id);
    exploit(&mut runtime, &[second], other.id);
    let ticks = (shared::DEPLOY_SECONDS + 10) * 20;
    until(&mut runtime, ticks, |runtime| {
        camp(runtime, second).is_some_and(|c| c.deployed)
    });
    exploit(&mut runtime, &[second, first], here.id);
    step(&mut runtime, 2);
    let still = camp(&runtime, second).expect("still camped");
    assert_eq!((still.site, still.deployed), (other.id, true));
    assert!(camp(&runtime, first).unwrap().deployed);
}

#[test]
fn a_rare_waits_for_its_age() {
    let (mut runtime, _) = rich_runtime(12345);
    let data = GameData::embedded();
    let Some(site) = runtime
        .rares()
        .iter()
        .copied()
        .find(|site| !crate::systems::revealed(&data, "ancient_age", site.rare))
    else {
        panic!("a site a later age reveals");
    };
    let (x, z) = site.at();
    let merchant = spawn_unit_at(&mut runtime, UnitType::Merchant, ME, (x + 4.0, z));
    step(&mut runtime, 1);
    exploit(&mut runtime, &[merchant], site.id);
    assert_eq!(camp(&runtime, merchant), None);
    // Once the age comes, it may.
    let age = data.rares.get(site.rare).unwrap().revealed_in.clone();
    order(
        &mut runtime,
        ME,
        GameCommand::ReachAge {
            age: AgeId::new(age),
        },
    );
    exploit(&mut runtime, &[merchant], site.id);
    assert_eq!(camp(&runtime, merchant).map(|c| c.site), Some(site.id));
}

#[test]
fn a_rares_bonus_counts_in_its_holders_modifiers() {
    let data = GameData::embedded();
    let salt = data.rares.get(Rare::Salt).unwrap();
    let Some(Effect::StorageBonus { amount }) = salt.effects.first() else {
        panic!("salt adds storage");
    };
    let without = Modifiers::compute(&[], "ancient_age", &[], &[], None, &data);
    let with = Modifiers::compute(&[], "ancient_age", &[], &[Rare::Salt], None, &data);
    assert_eq!(with.storage_bonus, without.storage_bonus + amount);
    // Twice is still once.
    let twice = Modifiers::compute(
        &[],
        "ancient_age",
        &[],
        &[Rare::Salt, Rare::Salt],
        None,
        &data,
    );
    assert_eq!(twice.storage_bonus, with.storage_bonus);
}

#[test]
fn three_sites_can_give_two_bonuses_and_a_third_kind_still_counts() {
    let (mut runtime, _) = rich_runtime(12345);
    let sites = first_age_sites(&runtime);
    let site = |rare, index| sites.iter().filter(|s| s.rare == rare).nth(index).unwrap();
    let send = |runtime: &mut SimRuntime, site: &MapRare| {
        let merchant = spawn_unit_at(runtime, UnitType::Merchant, ME, shared::spot(site.at(), 0));
        step(runtime, 1);
        exploit(runtime, &[merchant], site.id);
        merchant
    };
    let merchants = [
        send(&mut runtime, site(Rare::Copper, 0)),
        send(&mut runtime, site(Rare::Horses, 0)),
        send(&mut runtime, site(Rare::Copper, 1)),
    ];
    let deploy = (shared::DEPLOY_SECONDS + 1) * 20;
    step(&mut runtime, deploy);
    assert!(merchants
        .iter()
        .all(|&m| camp(&runtime, m).is_some_and(|c| c.deployed)));
    assert_eq!(me(&runtime).rares, [Rare::Horses, Rare::Copper]);

    send(&mut runtime, site(Rare::Salt, 0));
    step(&mut runtime, deploy);
    assert_eq!(me(&runtime).rares, [Rare::Horses, Rare::Salt, Rare::Copper]);
}
