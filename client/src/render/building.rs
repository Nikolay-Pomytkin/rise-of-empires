//! Building placement ghost. It previews the sim's placement rules: green
//! where the building may go, red (with the reason in the HUD) where the sim
//! would refuse it.

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use std::collections::BTreeSet;

use shared::{
    check_site, claim_nodes, grid_position, nearest_grid_step, BuildingType, EntityId, EntityType,
    Occupant, OccupantKind, Placement, PlayerId, WorldSnapshot,
};

use super::{layers, ArtAssets};
use crate::input::{BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::session::SimSession;

const GHOST_OK: Color = Color::srgba(0.75, 1.0, 0.75, 0.6);
const GHOST_BLOCKED: Color = Color::srgba(1.0, 0.4, 0.35, 0.6);

/// Everything on the map a new building must keep clear of, or (forests,
/// deposits, mines) may need nearby, from the latest snapshot: as the sim
/// counts them (`occupants_now` in `command_processor.rs`).
pub fn occupants(session: &SimSession) -> Vec<Occupant> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    let claimed = claimed_nodes(snapshot);
    let buildings = snapshot.entities.iter().filter_map(|entity| {
        let EntityType::Building(building) = entity.entity_type else {
            return None;
        };
        Some(Occupant {
            x: entity.position[0],
            z: entity.position[2],
            size: info.building_def(building)?.footprint,
            kind: OccupantKind::Building(building),
            owner: entity.owner,
            claimed: false,
        })
    });
    // The map's trees, peaks, fish and oil seeps, which no snapshot carries.
    let nodes = info.nodes().iter().map(|node| Occupant {
        x: node.position[0],
        z: node.position[2],
        size: node.resource.footprint(),
        kind: OccupantKind::Resource(node.resource),
        owner: None,
        claimed: claimed.contains(&node.id),
    });
    // Rare resource sites: nothing is built on one.
    let rares = info.rares().iter().map(|site| Occupant {
        x: site.position[0],
        z: site.position[2],
        size: shared::SITE_SIZE,
        kind: OccupantKind::Rare,
        owner: None,
        claimed: false,
    });
    buildings.chain(nodes).chain(rares).collect()
}

/// Every resource node a workplace has claimed (lumber camps' trees).
pub fn claimed_nodes(snapshot: &WorldSnapshot) -> BTreeSet<EntityId> {
    snapshot
        .entities
        .iter()
        .filter_map(|e| e.workplace.as_ref())
        .flat_map(|w| w.nodes.iter().copied())
        .collect()
}

/// The nodes `building` would claim centred on grid step `step`, if it is a
/// building whose workers each need a node of their own; empty otherwise.
/// The same rule the sim applies when the foundation is laid.
pub fn claim_preview(session: &SimSession, building: BuildingType, step: IVec2) -> Vec<EntityId> {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return Vec::new();
    };
    let Some(def) = info.building_def(building) else {
        return Vec::new();
    };
    let Some(work) = def.work.filter(|work| work.per_node) else {
        return Vec::new();
    };
    let radius = match def.placement {
        Placement::NearResource { radius, .. } => radius,
        Placement::Anywhere | Placement::Coast | Placement::OnDeposit { .. } => 0.0,
    };
    let claimed = claimed_nodes(snapshot);
    let free = info
        .nodes()
        .iter()
        .filter(|node| node.resource == work.resource && !claimed.contains(&node.id))
        .map(|node| (node.id, node.position[0], node.position[2]));
    // Every tree and peak, which stand in the workers' way.
    let solids: Vec<(f32, f32, f32)> = info
        .nodes()
        .iter()
        .filter(|node| node.resource.solid_half() > 0.0)
        .map(|node| {
            (
                node.position[0],
                node.position[2],
                node.resource.solid_half(),
            )
        })
        .collect();
    let (x, z) = grid_position(step.x, step.y);
    claim_nodes(
        info.map(),
        (x, z),
        radius,
        work.slots,
        free,
        work.resource.solid_half(),
        &solids,
        1,
    )
    .into_iter()
    .map(|claim| claim.node)
    .collect()
}

/// How near the pointer a deposit must be, in tiles, for a building that
/// stands on one to jump onto it.
const DEPOSIT_SNAP: f32 = 2.0;

/// Where `building` would go with the pointer at a point on the map: the
/// placement grid step (half tiles) nearest it, or, for a building that
/// stands on a deposit (an oil well), the nearest deposit within
/// [`DEPOSIT_SNAP`] tiles of it, so the player needn't find its exact middle.
pub fn placement_step(session: &SimSession, building: Option<BuildingType>, grid: Vec2) -> IVec2 {
    let plain = IVec2::new(nearest_grid_step(grid.x), nearest_grid_step(grid.y));
    let resource = match session
        .info
        .as_ref()
        .zip(building)
        .and_then(|(info, building)| info.building_def(building))
        .map(|def| def.placement)
    {
        Some(Placement::OnDeposit { resource }) => resource,
        _ => return plain,
    };
    let Some(info) = session.info.as_ref() else {
        return plain;
    };
    info.nodes()
        .iter()
        .filter(|node| node.resource == resource)
        .map(|node| (node.position[0], node.position[2]))
        .map(|(x, z)| ((Vec2::new(x, z) - grid).length(), x, z))
        .filter(|(d, ..)| *d <= DEPOSIT_SNAP)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(plain, |(_, x, z)| {
            IVec2::new(nearest_grid_step(x), nearest_grid_step(z))
        })
}

/// Why `building` can't go centred on grid step `step` (see
/// [`placement_step`]), judged with the same rules the sim applies to the
/// Build command. `None` means it can.
pub fn placement_problem(
    session: &SimSession,
    player: PlayerId,
    building: BuildingType,
    step: IVec2,
) -> Option<String> {
    let info = session.info.as_ref()?;
    let snapshot = session.current.as_ref()?;
    let def = info.building_def(building)?;
    // The sim's rules for wonders and for buildings that wait for an age,
    // before the site's.
    let me = snapshot.players.iter().find(|p| p.id == player)?;
    // Research it waits for, as the command card says; the card won't
    // start placing it, but nothing else stops `placing` being set.
    if let Some(reason) = info.locked_because(building, &me.researched_techs) {
        return Some(reason);
    }
    if let Some(age) = &def.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&me.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return Some(format!("Needs the {name}"));
        }
    }
    if def.is_wonder() {
        let standing = snapshot
            .entities
            .iter()
            .filter_map(|e| match e.entity_type {
                shared::EntityType::Building(kind) => {
                    Some((kind, e.owner, e.construction.is_none()))
                }
                _ => None,
            });
        if let Some(problem) = shared::wonder_problem(building, player, standing) {
            return Some(problem.describe());
        }
    }
    // What it requires of the player, as the sim will ask when the
    // foundation is laid.
    if let Some(lacking) = info.requires_first(building, player, snapshot) {
        return Some(lacking);
    }
    if let Err(problem) = check_site(
        info.map(),
        info.territory(),
        player,
        def,
        step.x,
        step.y,
        &occupants(session),
    ) {
        return Some(problem.describe());
    }
    (!me.resources.can_afford(&def.cost)).then(|| "Not enough resources".to_owned())
}

/// Marker component for placement ghost.
#[derive(Component)]
pub struct PlacementGhost(pub shared::BuildingType);

/// Update placement ghost position and visibility.
pub fn update_placement_ghost(
    mut commands: Commands,
    mut placement: ResMut<BuildingPlacementState>,
    input_state: Res<InputState>,
    selection: Res<SelectionState>,
    session: NonSend<SimSession>,
    art: Option<Res<ArtAssets>>,
    cultures: Res<crate::game_state::PlayerCultures>,
    mut ghost: Query<(
        Entity,
        &PlacementGhost,
        &mut Transform,
        &mut Sprite,
        &mut bevy::sprite::Anchor,
    )>,
) {
    // A wall is laid by two clicks along the border, and drawn as it would
    // go by `walls::update_wall_ghost`.
    if placement.placing.is_some_and(|building| building.is_wall()) {
        if let Ok((entity, ..)) = ghost.single() {
            commands.entity(entity).despawn();
        }
        return;
    }
    let step = input_state
        .mouse_grid
        .map(|grid| placement_step(&session, placement.placing, grid));
    let snapped = step.map(|step| {
        let (x, z) = grid_position(step.x, step.y);
        let screen = grid_to_screen(x, z);
        Vec3::new(screen.x, screen.y, layers::PLACEMENT_GHOST)
    });
    placement.blocked = match (placement.placing, step) {
        (Some(building), Some(step)) => {
            placement_problem(&session, selection.active_player, building, step)
        }
        _ => None,
    };
    let claims = match (placement.placing, step) {
        (Some(building), Some(step)) => claim_preview(&session, building, step),
        _ => Vec::new(),
    };
    if placement.claims != claims {
        placement.claims = claims;
    }
    let tint = if placement.blocked.is_some() {
        GHOST_BLOCKED
    } else {
        GHOST_OK
    };

    // Rebuild the ghost when the chosen building changes.
    if let Ok((entity, current, ..)) = ghost.single() {
        if placement.placing != Some(current.0) {
            commands.entity(entity).despawn();
        }
    }

    match (placement.placing, ghost.single_mut()) {
        (Some(building), Ok((_, current, mut transform, mut sprite, mut anchor)))
            if current.0 == building =>
        {
            if let Some(position) = snapped {
                transform.translation = position;
            }
            sprite.color = tint;
            // A dockyard turns its jetty toward the water under the cursor.
            let turned = match (building, step, session.info.as_ref(), art.as_deref()) {
                (shared::BuildingType::Dockyard, Some(step), Some(info), Some(art)) => {
                    let (x, z) = grid_position(step.x, step.y);
                    let footprint = info.building_def(building).map_or(3, |d| d.footprint);
                    let me = Some(selection.active_player);
                    shared::coast_side(info.map(), footprint, x, z)
                        .and_then(|side| art.dockyard(side, cultures.of(me), info.era_of(me)))
                }
                _ => None,
            };
            if let Some(art_sprite) = turned {
                if sprite.image != art_sprite.layers.base {
                    sprite.image = art_sprite.layers.base.clone();
                    sprite.custom_size = Some(art_sprite.size);
                    *anchor = art_sprite.anchor;
                }
            }
        }
        (Some(building), _) => {
            let position = snapped.unwrap_or(Vec3::new(0.0, 0.0, layers::PLACEMENT_GHOST));
            let kind = shared::EntityType::Building(building);
            // A translucent copy of the real building, or a block if art is missing.
            let (sprite, anchor) = match art.as_deref().and_then(|art| {
                let me = Some(selection.active_player);
                art.for_entity(
                    kind,
                    shared::EntityId(0),
                    cultures.of(me),
                    shared::Biome::Temperate,
                    session.info.as_ref().map_or(1, |info| info.era_of(me)),
                )
            }) {
                Some(art_sprite) => (
                    Sprite {
                        image: art_sprite.layers.base.clone(),
                        color: tint,
                        custom_size: Some(art_sprite.size),
                        ..default()
                    },
                    art_sprite.anchor,
                ),
                None => (
                    Sprite {
                        color: tint,
                        custom_size: Some(Vec2::new(120.0, 96.0)),
                        ..default()
                    },
                    bevy::sprite::Anchor::BOTTOM_CENTER,
                ),
            };
            commands.spawn((
                sprite,
                anchor,
                Transform::from_translation(position),
                PlacementGhost(building),
            ));
        }
        (None, _) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shared::{AgeId, AiDifficulty, EntityId, EntityType, SkirmishSetup};

    /// A skirmish with player 1 in `age`, and `wonder` (if any) standing
    /// finished for player 2.
    fn session(age: &str, wonder: Option<BuildingType>) -> SimSession {
        let mut session = SimSession::default();
        let setup = SkirmishSetup::against_ai(1, AiDifficulty::Easy);
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            crate::session::DEFAULT_SEED,
            &setup,
        );
        let snapshot = session.current.as_mut().unwrap();
        for player in &mut snapshot.players {
            player.current_age = AgeId(age.to_owned());
        }
        if let Some(kind) = wonder {
            let mut built = snapshot
                .entities
                .iter()
                .find(|e| e.owner == Some(PlayerId(2)))
                .cloned()
                .unwrap();
            built.id = EntityId::new(9_000);
            built.entity_type = EntityType::Building(kind);
            built.construction = None;
            snapshot.entities.push(built);
        }
        session
    }

    #[test]
    fn the_ghost_gives_the_sims_reasons_for_a_wonder() {
        let gardens = BuildingType::HangingGardens;
        let anywhere = IVec2::new(0, 0);
        let me = PlayerId::PLAYER_1;
        assert_eq!(
            placement_problem(&session("ancient_age", None), me, gardens, anywhere).as_deref(),
            Some("Needs the Classical Age")
        );
        assert_eq!(
            placement_problem(
                &session("classical_age", Some(gardens)),
                me,
                gardens,
                anywhere
            ),
            Some(shared::SiteProblem::WonderBuilt.describe())
        );
        // Someone else's wonder doesn't stop this one.
        let other = placement_problem(
            &session("classical_age", Some(BuildingType::Colossus)),
            me,
            gardens,
            anywhere,
        );
        assert_ne!(other, Some(shared::SiteProblem::WonderBuilt.describe()));
    }

    #[test]
    fn a_dockyard_replaces_your_wall_on_its_coast() {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            9_001_337,
            &SkirmishSetup::default(),
        );
        let me = PlayerId::PLAYER_1;
        let step = IVec2::new(shared::tile_grid_step(-37), shared::tile_grid_step(-148));
        // A dockyard costs 50 stone, and a skirmish starts with none.
        session.current.as_mut().unwrap().players[0].resources.stone = 50;
        assert_eq!(
            placement_problem(&session, me, BuildingType::Dockyard, step),
            None
        );

        // One piece on the water-facing edge, retargeted for each case.
        let piece = shared::MapNode {
            id: EntityId::new(9_100),
            resource: shared::ResourceType::Wood,
            position: [-37.0, 0.0, -149.0],
        }
        .entity();
        session.current.as_mut().unwrap().entities.push(piece);
        let blocked = Some(shared::SiteProblem::Occupied.describe());
        for (kind, owner, expected) in [
            (BuildingType::Wall, me, None),
            (BuildingType::Gate, me, None),
            (BuildingType::Wall, PlayerId::PLAYER_2, blocked.clone()),
            (BuildingType::Barracks, me, blocked),
        ] {
            {
                let placed = session
                    .current
                    .as_mut()
                    .unwrap()
                    .entities
                    .last_mut()
                    .unwrap();
                placed.entity_type = EntityType::Building(kind);
                placed.owner = Some(owner);
            }
            assert_eq!(
                placement_problem(&session, me, BuildingType::Dockyard, step),
                expected,
                "{kind:?} owned by {owner:?}",
            );
        }
    }
}
