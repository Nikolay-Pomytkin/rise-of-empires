//! One land flood from all the starting citizens. A tile belongs to the
//! first seat that reaches it. Where two floods meet, both can walk there
//! for much the same cost, even on a coast or around a mountain.

use super::{SimPosition, SkirmishLayout, SplitMix, World};
use crate::{systems::TerritoryMap, MapNodes, MapRares, Ruins, SimWorld, WorldMap};
use shared::{Ruin, Terrain};
use std::collections::VecDeque;

const HOME_WALK: u32 = 32;
const OUTSIDE: f32 = 26.0;
const CONTESTED: f32 = 42.0;

pub(crate) fn place_ruins(world: &mut World, bases: &[SkirmishLayout]) {
    let map = &world.resource::<WorldMap>().0;
    let half = map.half();
    let side = (2 * half + 1) as usize;
    let index = |x: i32, z: i32| (z + half) as usize * side + (x + half) as usize;
    let mut rng = SplitMix(map.terrain_digest() ^ 0xd731_ad04_2c86_91b3);

    // Leave room for the whole landmark, and for a walker along each
    // edge of the flood. Even a solid halfway between tiles stops a step.
    let mut blocked = vec![false; side * side];
    let mut crowded = blocked.clone();
    let mut keep_clear = |x: f32, z: f32, solid: f32| {
        let reach = solid + shared::UNIT_RADIUS + 0.5;
        for tz in (z.ceil() as i32 - 4).max(-half)..=(z.floor() as i32 + 4).min(half) {
            for tx in (x.ceil() as i32 - 4).max(-half)..=(x.floor() as i32 + 4).min(half) {
                let i = index(tx, tz);
                crowded[i] = true;
                blocked[i] |=
                    solid > 0.0 && (tx as f32 - x).abs() < reach && (tz as f32 - z).abs() < reach;
            }
        }
    };
    for node in world.resource::<MapNodes>().all() {
        keep_clear(
            node.position[0],
            node.position[2],
            node.resource.solid_half(),
        );
    }
    for site in world.resource::<MapRares>().all() {
        keep_clear(site.position[0], site.position[2], 0.0);
    }
    let sim = world.resource::<SimWorld>();
    for base in bases {
        let town = sim.get_bevy_entity(base.town_center).unwrap();
        let size = world.get::<crate::Building>(town).unwrap().footprint;
        keep_clear(base.start.0, base.start.1, size as f32 / 2.0);
    }

    let mut queue = VecDeque::new();
    let mut from = vec![0u8; side * side];
    for base in bases {
        for &id in &base.citizens {
            let citizen = sim.get_bevy_entity(id).unwrap();
            let pos = world.get::<SimPosition>(citizen).unwrap();
            let (x, z) = (pos.x.round() as i32, pos.z.round() as i32);
            if map.terrain(x, z) == Terrain::Land && !blocked[index(x, z)] {
                from[index(x, z)] = base.player.0;
                queue.push_back((x, z, 0u32));
            }
        }
    }

    let territory = &world.resource::<TerritoryMap>().0;
    let mut home = vec![None; bases.len()];
    let mut contests = Vec::new();
    while let Some((x, z, steps)) = queue.pop_front() {
        let i = index(x, z);
        let seat = from[i];
        let mut frontier = false;
        for (tx, tz) in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
            if map.terrain(tx, tz) != Terrain::Land {
                continue;
            }
            let j = index(tx, tz);
            if blocked[j] {
                continue;
            }
            if from[j] == 0 {
                from[j] = seat;
                queue.push_back((tx, tz, steps + 1));
            } else if from[j] != seat {
                frontier = true;
            }
        }
        let slot = usize::from(seat - 1);
        let best = home[slot];
        let gap = steps.abs_diff(HOME_WALK);
        if crowded[i] || (!frontier && best.as_ref().is_some_and(|&(d, _, _)| d < gap)) {
            continue;
        }
        let clear = |radius: f32| {
            bases
                .iter()
                .all(|b| shared::distance(b.start.0, b.start.1, x as f32, z as f32) >= radius)
        };
        if !clear(OUTSIDE)
            || territory.owner(x, z).is_some()
            || !(-1..=1).all(|dz| (-1..=1).all(|dx| map.terrain(x + dx, z + dz) == Terrain::Land))
        {
            continue;
        }
        let candidate = (gap, rng.next(), (x, z));
        // Even on crowded maps, two starting caches mustn't overlap.
        if best.is_none_or(|old| candidate < old)
            && home.iter().enumerate().all(|(index, other)| {
                index == slot
                    || other.is_none_or(|(_, _, (a, b))| {
                        shared::distance(x as f32, z as f32, a as f32, b as f32) >= 10.0
                    })
            })
        {
            home[slot] = Some(candidate);
        }
        if frontier && clear(CONTESTED) {
            contests.push((rng.next(), (x, z)));
        }
    }

    let mut sites: Vec<_> = home
        .into_iter()
        .flatten()
        .map(|(_, _, tile)| Ruin { tile, pickup: None })
        .collect();
    let limit = sites.len() + 2;
    contests.sort_unstable();
    for (_, tile) in contests {
        if sites
            .iter()
            .all(|r| shared::distance(r.at().0, r.at().1, tile.0 as f32, tile.1 as f32) >= 24.0)
        {
            sites.push(Ruin { tile, pickup: None });
            if sites.len() == limit {
                break;
            }
        }
    }
    world.insert_resource(Ruins(sites));
}
