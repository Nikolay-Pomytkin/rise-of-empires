//! A share for every start. What is scattered over the map lies where it
//! falls: one start has six stands of trees just beyond its borders, another
//! none. With fair starts ([`shared::SkirmishSetup::fair_starts`]) one that
//! has much less within reach than is usual on its map is given more.

use super::{
    open_water, spawn_forest, spawn_mountain, spawn_resource, SplitMix, FISH_SPACING,
    START_CLEARING,
};
use crate::world::MapNodes;
use bevy_ecs::world::World;
use shared::{distance, GameMap, ResourceType, BORDER_RADIUS};

type Point = (f32, f32);

/// As far as a player's second city reaches, in tiles: it stands inside the
/// borders of the first and claims as much land again.
pub(super) const REACH: f32 = 40.0;
/// A start is given more until it has this share of what is usual within
/// [`REACH`] of the starts of its map, in percent.
pub(super) const LEAST: usize = 80;
/// Stands of trees, ranges and schools of fish are weighed for on every
/// third tile.
const STEP: usize = 3;
/// A new stand or range keeps this far from every other node, in tiles, as
/// the starting ranges do: five for the stand and five to walk between.
const APART: f32 = 10.0;
/// How often everyone is looked at again: what one is given raises what is
/// usual for all.
const ROUNDS: usize = 4;

/// How many nodes of `resource` lie within [`REACH`] of each start. Those on
/// other land don't count, but fish do wherever they are.
pub(super) fn within_reach(
    world: &World,
    map: &GameMap,
    regions: &shared::LandRegions,
    resource: ResourceType,
) -> Vec<usize> {
    let nodes = world.resource::<MapNodes>().all();
    let count = |&(sx, sz): &Point| {
        let home = regions.at(sx, sz);
        let near = nodes.iter().filter(|node| {
            let (x, z) = (node.position[0], node.position[2]);
            node.resource == resource
                && distance(sx, sz, x, z) <= REACH
                && (resource == ResourceType::Food || regions.at(x, z) == home)
        });
        near.count()
    };
    map.starts().iter().map(count).collect()
}

/// Give every start with much less of `resource` within reach than usual
/// what it lacks, as far as there is room for it.
pub(super) fn even_out(world: &mut World, map: &GameMap, resource: ResourceType) {
    let regions = map.land_regions();
    let mut have = within_reach(world, map, &regions, resource);
    let mut rng = SplitMix(map.terrain_digest() ^ 0x5a4e_0000 ^ resource as u64);
    for _ in 0..ROUNDS {
        let before = have.clone();
        for (seat, &start) in map.starts().iter().enumerate() {
            let home = regions.at(start.0, start.1);
            let short = |counts: &[usize]| {
                let enough = counts.iter().sum::<usize>() * LEAST / (100 * counts.len());
                enough.saturating_sub(counts[seat])
            };
            let candidates = spots(start, &mut rng);
            for &spot in &candidates {
                let lacks = short(&have);
                if lacks == 0 {
                    break;
                }
                let there = regions.at(spot.0, spot.1);
                let more = match resource {
                    ResourceType::Food => school(world, map, spot, lacks),
                    _ if there != home || !has_room(world, map, resource, spot) => continue,
                    ResourceType::Stone => {
                        spawn_mountain(world, map, spot, lacks.clamp(3, 6), &mut rng).len()
                    }
                    _ => spawn_forest(world, map, spot, lacks.clamp(4, 14), &mut rng).len(),
                };
                // It may lie within a neighbour's reach as well.
                if more > 0 {
                    have = within_reach(world, map, &regions, resource);
                }
            }
            if resource == ResourceType::Wood
                && map.geography() != shared::Geography::Original
                && short(&have) > 0
                && small_grove(world, map, &regions, start, &candidates, &mut rng)
            {
                have = within_reach(world, map, &regions, resource);
            }
        }
        if have == before {
            break;
        }
    }
}

/// Every place round `start` for a stand to lie wholly within [`REACH`], in a
/// seeded order.
fn spots(start: Point, rng: &mut SplitMix) -> Vec<Point> {
    let most = REACH as i32 - 5;
    let mut spots: Vec<(u64, Point)> = Vec::new();
    for dz in (-most..=most).step_by(STEP) {
        for dx in (-most..=most).step_by(STEP) {
            if dx * dx + dz * dz <= most * most {
                spots.push((rng.next(), (start.0 + dx as f32, start.1 + dz as f32)));
            }
        }
    }
    spots.sort_by_key(|&(order, _)| order);
    spots.into_iter().map(|(_, spot)| spot).collect()
}

/// A bay sometimes leaves no room for a full five-tile radius. Try a
/// four-tree stand on the same sites. Check each trunk for the five tiles
/// of walking room that a larger stand would leave around it.
fn small_grove(
    world: &mut World,
    map: &GameMap,
    regions: &shared::LandRegions,
    start: Point,
    candidates: &[Point],
    rng: &mut SplitMix,
) -> bool {
    let home = regions.at(start.0, start.1);
    let trees = super::forest_offsets(rng, 4);
    for &(cx, cz) in candidates {
        if map
            .starts()
            .iter()
            .any(|&(x, z)| distance(cx, cz, x, z) <= START_CLEARING)
        {
            continue;
        }
        let fits =
            |&(dx, dz): &Point| {
                let (x, z) = (cx + dx, cz + dz);
                regions.at(x, z) == home
                    && world.resource::<MapNodes>().all().iter().all(|node| {
                        distance(x, z, node.position[0], node.position[2]) >= APART - 5.0
                    })
            };
        if trees.iter().all(fits) {
            for &(dx, dz) in &trees {
                spawn_resource(world, ResourceType::Wood, cx + dx, cz + dz);
            }
            return true;
        }
    }
    false
}

/// Whether a stand of trees or a range fits at `spot`, by the rules for the
/// wild ones: dry all round, off every start's own ground and clear of
/// everything else.
fn has_room(world: &World, map: &GameMap, resource: ResourceType, spot: Point) -> bool {
    let (x, z) = spot;
    let clearing = match resource {
        ResourceType::Stone => BORDER_RADIUS + 6.0,
        _ => START_CLEARING,
    };
    let far = |&(sx, sz): &Point| distance(x, z, sx, sz) > clearing;
    let dry = |dx: i32, dz: i32| map.is_land(x + dx as f32, z + dz as f32);
    let clear = |node: &shared::MapNode| {
        distance(x, z, node.position[0], node.position[2]) >= APART
            || node.resource == ResourceType::Food
    };
    map.starts().iter().all(far)
        && (-1..=1).all(|dx| (-1..=1).all(|dz| dry(5 * dx, 5 * dz)))
        && world.resource::<MapNodes>().all().iter().all(clear)
}

/// Up to `count` fish sites, three at most, side by side in open water: how
/// many there was room for.
fn school(world: &mut World, map: &GameMap, (x, z): Point, count: usize) -> usize {
    let mut placed = 0;
    for i in 0..count.min(3) {
        let (x, z) = ((x + 3.0 * i as f32).round(), z.round());
        let crowded = |node: &shared::MapNode| {
            distance(x, z, node.position[0], node.position[2]) < FISH_SPACING
        };
        let nodes = world.resource::<MapNodes>().all();
        if open_water(map, x, z) && !nodes.iter().any(crowded) {
            spawn_resource(world, ResourceType::Food, x, z);
            placed += 1;
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SimRuntime;
    use shared::{AiDifficulty, MapKind, Opening, SkirmishSetup};

    /// On many maps of a kind nobody has much less of the trees and the peaks
    /// within reach than is usual there, and everybody has two seeps of oil
    /// and two rare sites on their own land.
    fn everyone_has_a_share(kind: MapKind) {
        for seed in 0..24 {
            let setup = SkirmishSetup {
                map: kind,
                opening: [Opening::Waterside, Opening::Inland][seed as usize % 2],
                ..SkirmishSetup::against_ai(1 + (seed / 2) as u8 % 7, AiDifficulty::Hard)
            };
            let (runtime, _) = SimRuntime::start_match(20, seed, &setup);
            let map = runtime.map();
            let regions = map.land_regions();
            // Counted here on its own, on the start's land and `reach` tiles
            // round it.
            let each = |wanted: ResourceType, reach: f32| -> Vec<usize> {
                let count = |&(sx, sz): &Point| {
                    let near = |node: &&shared::MapNode| {
                        let (x, z) = (node.position[0], node.position[2]);
                        node.resource == wanted
                            && distance(sx, sz, x, z) <= reach
                            && regions.at(x, z) == regions.at(sx, sz)
                    };
                    runtime.nodes().iter().filter(near).count()
                };
                map.starts().iter().map(count).collect()
            };
            for resource in [ResourceType::Wood, ResourceType::Stone] {
                let have = each(resource, 40.0);
                let usual = have.iter().sum::<usize>() / have.len();
                let least = have.iter().min().expect("starts");
                assert!(
                    100 * least >= 70 * usual,
                    "{kind:?}, seed {seed}: {resource:?} within reach {have:?}"
                );
            }
            let oil = each(ResourceType::Oil, BORDER_RADIUS);
            assert!(
                oil.iter().all(|&n| n >= 2),
                "{kind:?}, seed {seed}: {oil:?}"
            );
            for &(sx, sz) in map.starts() {
                let rares = runtime.rares().iter().filter(|site| {
                    distance(sx, sz, site.position[0], site.position[2]) <= BORDER_RADIUS
                });
                assert!(rares.count() >= 2, "{kind:?}, seed {seed}: no rares");
            }
        }
    }

    /// Whether these two stand closer together than any two of one stand or
    /// range do.
    fn crowded(a: &shared::MapNode, b: &shared::MapNode) -> bool {
        let ([ax, _, az], [bx, _, bz]) = (a.position, b.position);
        let sizes = a.resource.footprint() + b.resource.footprint();
        a.resource.solid_half() > 0.0
            && b.resource.solid_half() > 0.0
            && distance(ax, az, bx, bz) < 0.36 * sizes as f32
    }

    #[test]
    fn what_is_added_lies_as_the_wild_stands_do() {
        let mut added = 0;
        for (kind, seed) in MapKind::CHOICES.into_iter().zip(31..) {
            // A match in which nobody was given anything, to see what is new.
            let setup = SkirmishSetup {
                map: kind,
                fair_starts: false,
                ..SkirmishSetup::against_ai(7, AiDifficulty::Hard)
            };
            let (mut runtime, _) = SimRuntime::start_match(20, seed, &setup);
            let map = runtime.map().clone();
            let world = runtime.world_mut();
            let before = world.resource::<MapNodes>().all().len();
            even_out(world, &map, ResourceType::Wood);
            even_out(world, &map, ResourceType::Stone);
            let nodes = world.resource::<MapNodes>().all();
            for (i, new) in nodes.iter().enumerate().skip(before) {
                let [x, _, z] = new.position;
                assert!(map.is_land(x, z), "{kind:?}: {new:?}");
                let on_it = nodes[..i].iter().find(|old| crowded(old, new));
                assert_eq!(on_it, None, "{kind:?}: {new:?}");
                let home = |&(sx, sz): &Point| distance(x, z, sx, sz) <= START_CLEARING - 6.0;
                assert!(!map.starts().iter().any(home), "{kind:?}: {new:?}");
            }
            added += nodes.len() - before;
        }
        assert!(added > 100, "{added}");
    }

    #[test]
    fn a_tree_across_the_water_is_nobodys_share() {
        let mut planted = 0;
        for seed in 0..12 {
            let setup = SkirmishSetup {
                map: MapKind::Islands,
                ..SkirmishSetup::against_ai(7, AiDifficulty::Hard)
            };
            let (mut runtime, _) = SimRuntime::start_match(20, seed, &setup);
            let map = runtime.map().clone();
            let regions = map.land_regions();
            let world = runtime.world_mut();
            for (seat, &(sx, sz)) in map.starts().iter().enumerate() {
                let most = REACH as i32;
                let around = (-most..=most).flat_map(|dz| (-most..=most).map(move |dx| (dx, dz)));
                // A tile of another island within reach, if there is one.
                let other = around
                    .map(|(dx, dz)| (sx + dx as f32, sz + dz as f32))
                    .filter(|&(x, z)| map.is_land(x, z) && distance(sx, sz, x, z) <= REACH)
                    .find(|&(x, z)| regions.at(x, z) != regions.at(sx, sz));
                let Some((x, z)) = other else { continue };
                let wood = |world: &World| within_reach(world, &map, &regions, ResourceType::Wood);
                let before = wood(world)[seat];
                spawn_resource(world, ResourceType::Wood, x, z);
                assert_eq!(wood(world)[seat], before, "seed {seed}: {x}, {z}");
                planted += 1;
            }
        }
        assert!(planted > 0);
    }

    #[test]
    fn oil_is_looked_for_further_out_only_where_starts_are_fair() {
        use super::super::{round_a_start, START_OIL_REACH};
        for (fair_starts, reaches) in [(true, 3), (false, 1)] {
            let setup = SkirmishSetup {
                fair_starts,
                ..SkirmishSetup::against_ai(3, AiDifficulty::Hard)
            };
            let (runtime, _) = SimRuntime::start_match(20, 5, &setup);
            let looked: Vec<_> = round_a_start(runtime.map(), 2, START_OIL_REACH).collect();
            // All eight directions at the usual distance before any other.
            assert_eq!(looked.len(), 8 * reaches);
            let usual = START_OIL_REACH[0] as f32;
            assert!(looked[..8]
                .iter()
                .all(|&(_, r)| r <= usual && r > 0.7 * usual));
        }
    }

    #[test]
    fn a_start_keeps_its_own_ground_to_itself() {
        for (kind, seed) in MapKind::CHOICES.into_iter().zip(31..) {
            let setup = SkirmishSetup {
                map: kind,
                ..SkirmishSetup::against_ai(7, AiDifficulty::Hard)
            };
            let (runtime, _) = SimRuntime::start_match(20, seed, &setup);
            // Only the start's own grove and ridge belong here.
            for &(sx, sz) in runtime.map().starts() {
                let near = |what: ResourceType, reach: f32| {
                    let near = |node: &&shared::MapNode| {
                        node.resource == what
                            && distance(sx, sz, node.position[0], node.position[2]) <= reach
                    };
                    runtime.nodes().iter().filter(near).count()
                };
                let grove = near(ResourceType::Wood, START_CLEARING - 6.0);
                assert_eq!(grove, super::super::START_FOREST, "{kind:?}");
                assert_eq!(
                    near(ResourceType::Stone, shared::CITY_RADIUS),
                    1,
                    "{kind:?}"
                );
                assert_eq!(
                    near(ResourceType::Stone, BORDER_RADIUS),
                    super::super::START_MOUNTAIN,
                    "{kind:?}"
                );
            }
        }
    }

    // One each, so that they run side by side.
    #[test]
    fn everyone_has_a_share_on_islands() {
        everyone_has_a_share(MapKind::Islands);
    }

    #[test]
    fn everyone_has_a_share_west_and_east() {
        everyone_has_a_share(MapKind::EastWest);
    }

    #[test]
    fn everyone_has_a_share_north_and_south() {
        everyone_has_a_share(MapKind::NorthSouth);
    }

    #[test]
    fn everyone_has_a_share_in_riverlands() {
        everyone_has_a_share(MapKind::Riverlands);
    }

    #[test]
    fn everyone_has_a_share_round_the_inland_sea() {
        everyone_has_a_share(MapKind::InlandSea);
    }

    #[test]
    fn everyone_has_a_share_on_twin_bays() {
        everyone_has_a_share(MapKind::TwinBays);
    }
}
