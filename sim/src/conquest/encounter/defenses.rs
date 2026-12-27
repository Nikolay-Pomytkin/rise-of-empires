//! Place the defending province before the troops look for room at the gate.
use super::*;
use crate::{Building, MapNodes, MapRares, Owner, Ruins, SimPosition, TickConfig, Unit};
use shared::{check_site, grid_position, nearest_grid_step, Occupant, OccupantKind};

#[allow(clippy::too_many_arguments)]
pub(super) fn place(
    mut commands: Commands,
    encounter: Res<Encounter>,
    data: Res<GameData>,
    tick: Res<TickConfig>,
    map: Res<WorldMap>,
    territory: Res<systems::TerritoryMap>,
    nodes: Res<MapNodes>,
    rares: Res<MapRares>,
    ruins: Res<Ruins>,
    buildings: Query<(&Building, &Owner, &SimPosition)>,
    units: Query<&SimPosition, With<Unit>>,
    mut world: ResMut<SimWorld>,
    mut ids: ResMut<EntityIdGenerator>,
) -> Result<(), String> {
    let Some(plan) = &encounter.deployment else {
        return Ok(());
    };
    if plan.strength < 2 {
        return Ok(());
    }
    let seat = usize::from(!encounter.defending);
    let player = PlayerId(seat as u8 + 1);
    let (cx, cz) = map.0.starts()[seat];
    let land = map.0.land_regions();
    let home = land.at(cx, cz);
    let mut ground: Vec<_> = buildings
        .iter()
        .map(|(b, owner, at)| Occupant {
            x: at.x,
            z: at.z,
            size: b.footprint,
            kind: OccupantKind::Building(b.building_type),
            owner: Some(owner.player_id),
            claimed: false,
        })
        .chain(nodes.all().iter().map(|node| Occupant {
            x: node.position[0],
            z: node.position[2],
            size: node.resource.footprint(),
            kind: OccupantKind::Resource(node.resource),
            owner: None,
            claimed: false,
        }))
        .chain(rares.all().iter().map(|site| Occupant {
            x: site.position[0],
            z: site.position[2],
            size: shared::SITE_SIZE,
            kind: OccupantKind::Rare,
            owner: None,
            claimed: false,
        }))
        .chain(ruins.0.iter().filter_map(|cache| cache.ground(player)))
        .collect();

    // Prefer a street between lots. Try nearby half tiles on awkward
    // coastlines. Integer distances and fixed tie breaks keep saves stable.
    let mut offsets: Vec<_> = (-22i32..=22)
        .flat_map(|z| (-22i32..=22).map(move |x| (x, z)))
        .filter(|(x, z)| x.abs().max(z.abs()) >= 8)
        .collect();
    for kind in crate::conquest::defenses(plan.strength, encounter.start_age) {
        let def = data
            .building_defs
            .for_type(kind)
            .ok_or("Missing provincial building.")?;
        let (dx, dz) = match kind {
            BuildingType::Barracks => (10, 0),
            BuildingType::Library => (0, 10),
            BuildingType::Farm => (10, 9),
            BuildingType::Temple => (-10, 0),
            _ => (0, -11),
        };
        offsets.sort_unstable_by_key(|&(x, z)| ((x - dx).pow(2) + (z - dz).pow(2), z, x));
        let lot = offsets.iter().find_map(|&(ox, oz)| {
            let (gx, gz) = (nearest_grid_step(cx) + ox, nearest_grid_step(cz) + oz);
            let (x, z) = grid_position(gx, gz);
            if land.at(x, z) != home
                || units
                    .iter()
                    .any(|p| shared::squares_overlap(x, z, def.footprint, p.x, p.z, 1))
            {
                return None;
            }
            check_site(&map.0, &territory.0, player, def, gx, gz, &ground).ok()?;
            Some((x, z))
        });
        let Some((x, z)) = lot else {
            // A narrow island should never invalidate a pending expedition.
            world.get_player_mut(player).unwrap().resources += def.cost;
            continue;
        };
        systems::spawn_building(
            &mut commands,
            &mut world,
            &mut ids,
            def,
            tick.tick_rate,
            player,
            (x, z),
            true,
        );
        ground.push(Occupant {
            x,
            z,
            size: def.footprint,
            kind: OccupantKind::Building(kind),
            owner: Some(player),
            claimed: false,
        });
    }
    Ok(())
}
