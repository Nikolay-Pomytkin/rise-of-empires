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
fn a_site_takes_four_merchants() {
    let (mut runtime, _) = rich_runtime(12345);
    let site = first_age_sites(&runtime)[0];
    let (x, z) = site.at();
    let merchants: Vec<EntityId> = (0..5)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Merchant,
                ME,
                (x + 4.0, z + i as f32),
            )
        })
        .collect();
    step(&mut runtime, 1);
    exploit(&mut runtime, &merchants, site.id);
    let sent = merchants
        .iter()
        .filter(|&&m| camp(&runtime, m).is_some())
        .count();
    assert_eq!(sent, shared::MERCHANT_SPOTS);
}

#[test]
fn a_camped_merchant_sent_to_a_full_site_keeps_its_camp() {
    let (mut runtime, _) = rich_runtime(12345);
    let sites = first_age_sites(&runtime);
    let (full, other) = (sites[0], sites[1]);
    let (x, z) = full.at();
    let four: Vec<EntityId> = (0..shared::MERCHANT_SPOTS)
        .map(|i| {
            spawn_unit_at(
                &mut runtime,
                UnitType::Merchant,
                ME,
                (x + 4.0, z + i as f32),
            )
        })
        .collect();
    let fifth = spawn_unit_at(
        &mut runtime,
        UnitType::Merchant,
        ME,
        shared::spot(other.at(), 0),
    );
    step(&mut runtime, 1);
    exploit(&mut runtime, &four, full.id);
    exploit(&mut runtime, &[fifth], other.id);
    let ticks = (shared::DEPLOY_SECONDS + 10) * 20;
    until(&mut runtime, ticks, |runtime| {
        camp(runtime, fifth).is_some_and(|c| c.deployed)
    });
    step(&mut runtime, 2);
    assert_eq!(me(&runtime).rares, vec![other.rare]);

    // Sent to the site with no place left, it stays camped where it is.
    exploit(&mut runtime, &[fifth], full.id);
    step(&mut runtime, 2);
    let still = camp(&runtime, fifth).expect("still camped");
    assert_eq!((still.site, still.deployed), (other.id, true));
    assert_eq!(me(&runtime).rares, vec![other.rare]);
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
