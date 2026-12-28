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
pub fn occupants(
    session: &SimSession,
    viewer: PlayerId,
    fog: Option<&crate::fog::FogOfWar>,
) -> Vec<Occupant> {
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
    let ruins = snapshot
        .ruins
        .iter()
        .filter(|site| crate::rare_sites::shows_ruin(site, viewer, fog))
        .filter_map(|site| site.ground(viewer));
    buildings.chain(nodes).chain(rares).chain(ruins).collect()
}

/// Every resource node a workplace has claimed, including trees and peaks.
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
fn claim_preview(
    session: &SimSession,
    building: BuildingType,
    step: IVec2,
    fog: Option<&crate::fog::FogOfWar>,
) -> Vec<shared::NodeClaim> {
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
    // Project only explored nodes. The actual foundation is still checked
    // against all nodes by the simulation.
    let known = || {
        info.nodes()
            .iter()
            .filter(|n| fog.is_none_or(|f| f.explored_near(n.position[0], n.position[2], 0)))
    };
    let free = known()
        .filter(|node| node.resource == work.resource && !claimed.contains(&node.id))
        .map(|node| (node.id, node.position[0], node.position[2]));
    // Every tree and peak, which stand in the workers' way.
    let solids: Vec<(f32, f32, f32)> = known()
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
        work.workers_per_node,
    )
}

/// Show an existing claim only when the player can see the workplace and
/// knows the node. The placement rules still account for all claims.
fn collect_nearby_claims(
    session: &SimSession,
    viewer: PlayerId,
    building: BuildingType,
    step: IVec2,
    fog: Option<&crate::fog::FogOfWar>,
    taken: &mut Vec<EntityId>,
) {
    let (Some(info), Some(snapshot)) = (session.info.as_ref(), session.current.as_ref()) else {
        return;
    };
    let Some(Placement::NearResource {
        resource, radius, ..
    }) = info.building_def(building).map(|def| def.placement)
    else {
        return;
    };
    let (x, z) = grid_position(step.x, step.y);
    for site in &snapshot.entities {
        if site.entity_type != EntityType::Building(building)
            || fog.is_some_and(|f| !f.shows(viewer, site.owner, site.position[0], site.position[2]))
        {
            continue;
        }
        let Some(work) = &site.workplace else {
            continue;
        };
        for node in work.nodes.iter().filter_map(|&id| info.node(id)) {
            let [px, _, pz] = node.position;
            if node.resource == resource
                && shared::distance(x, z, px, pz) <= radius
                && fog.is_none_or(|f| f.explored_near(px, pz, 0))
            {
                taken.push(node.id);
            }
        }
    }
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
    fog: Option<&crate::fog::FogOfWar>,
) -> Option<String> {
    placement_check(session, player, building, step, fog).map(|(_, message)| message)
}

/// Keep the typed refusal alongside the local explanation. Only the
/// pointer's commit path records one, never a preview.
pub(crate) fn placement_check(
    session: &SimSession,
    player: PlayerId,
    building: BuildingType,
    step: IVec2,
    fog: Option<&crate::fog::FogOfWar>,
) -> Option<(protocol::telemetry::PlacementOutcome, String)> {
    use protocol::telemetry::PlacementOutcome::*;
    let info = session.info.as_ref()?;
    let snapshot = session.current.as_ref()?;
    let def = info.building_def(building)?;
    // The sim's rules for wonders and for buildings that wait for an age,
    // before the site's.
    let me = snapshot.players.iter().find(|p| p.id == player)?;
    // Research it waits for, as the command card says; the card won't
    // start placing it, but nothing else stops `placing` being set.
    if let Some(reason) = info.locked_because(building, &me.researched_techs) {
        return Some((Requirements, reason));
    }
    if let Some(age) = &def.required_age {
        let tree = info.tech_tree();
        if !tree.age_reached(&me.current_age.0, age) {
            let name = tree
                .get_age(age)
                .map_or(age.as_str(), |age| age.name.as_str());
            return Some((Requirements, format!("Needs the {name}")));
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
            return Some((Requirements, problem.describe()));
        }
    }
    // What it requires of the player, as the sim will ask when the
    // foundation is laid.
    if let Some(lacking) = info.requires_first(building, player, snapshot) {
        return Some((Requirements, lacking));
    }
    let taken = occupants(session, player, fog);
    if let Err(problem) = check_site(
        info.map(),
        info.territory(),
        player,
        def,
        step.x,
        step.y,
        &taken,
    ) {
        use shared::SiteProblem;
        // Name our own obstructions only. An overlap must never identify
        // an unseen rival, or a resource in unexplored territory.
        let (x, z) = grid_position(step.x, step.y);
        let reason = match problem {
            SiteProblem::Occupied => taken
                .iter()
                .find_map(|o| {
                    let OccupantKind::Building(kind) = o.kind else {
                        return None;
                    };
                    if o.owner != Some(player)
                        || !shared::squares_overlap(x, z, def.footprint, o.x, o.z, o.size)
                        || (building == BuildingType::Dockyard
                            && o.replaced_by_dockyard(player, (x, z), def.footprint))
                    {
                        return None;
                    }
                    Some(format!("Overlaps your {}", kind.noun()))
                })
                .unwrap_or_else(|| "Move clear of buildings and resources".into()),
            SiteProblem::OutsideCity => "Place the center inside a dashed city circle".into(),
            SiteProblem::NeedsResource(resource) => {
                match def.placement {
                    Placement::NearResource { radius, .. } => {
                        let what = if resource == shared::ResourceType::Stone {
                            "peak"
                        } else {
                            "tree"
                        };
                        format!("Needs an unclaimed {what} within {radius} tiles that workers can reach")
                    }
                    _ => problem.describe(),
                }
            }
            _ => problem.describe(),
        };
        let outcome = match problem {
            SiteProblem::Occupied => Occupied,
            SiteProblem::NeedsResource(_) | SiteProblem::NeedsDeposit(_) => NeedsResource,
            SiteProblem::OutsideCity => OutsideCity,
            SiteProblem::OutsideBorders => OutsideBorders,
            SiteProblem::OffMap | SiteProblem::Water | SiteProblem::NeedsCoast => Terrain,
            SiteProblem::CityLimit { .. }
            | SiteProblem::WonderBuilt
            | SiteProblem::AlreadyBuilding
            | SiteProblem::CityHasWonder => Requirements,
        };
        return Some((outcome, reason));
    }
    (!me.resources.can_afford(&def.cost)).then(|| {
        let missing = shared::ResourceType::ALL
            .into_iter()
            .filter_map(|r| {
                let n = def.cost.get(r).saturating_sub(me.resources.get(r));
                (n > 0).then(|| format!("{n} {}", r.word()))
            })
            .collect::<Vec<_>>();
        (Cost, format!("Short by {}", missing.join(", ")))
    })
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
    fog: Option<Res<crate::fog::FogOfWar>>,
    mut roads: Local<crate::planning::RoadPreview>,
    mut ghost: Query<(
        Entity,
        &PlacementGhost,
        &mut Transform,
        &mut Sprite,
        &mut bevy::sprite::Anchor,
    )>,
) {
    placement.forecast = None;
    placement.claims.clear();
    placement.claimed_nearby.clear();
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
        (Some(building), Some(step)) => placement_problem(
            &session,
            selection.active_player,
            building,
            step,
            fog.as_deref(),
        ),
        _ => None,
    };
    if let (Some(building), Some(step)) = (placement.placing, step) {
        collect_nearby_claims(
            &session,
            selection.active_player,
            building,
            step,
            fog.as_deref(),
            &mut placement.claimed_nearby,
        );
    }
    if let (Some(building), Some(step), None) = (placement.placing, step, &placement.blocked) {
        let claims = claim_preview(&session, building, step, fog.as_deref());
        placement
            .claims
            .extend(claims.iter().map(|claim| claim.node));
        placement.forecast = crate::planning::Forecast::at(
            &session,
            selection.active_player,
            building,
            step,
            &claims,
            fog.as_deref(),
            &mut roads,
        );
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

/// Paint the planned streets and affected lots on the ground so they stay
/// under roofs, units and fog, and move with the camera between snapshots.
#[derive(Component)]
pub(crate) struct PlanMark;

#[derive(Default, PartialEq)]
pub(super) struct PlanLines {
    ring: Vec<[Vec2; 2]>,
    path: Vec<[Vec2; 2]>,
    plots: Vec<[Vec2; 2]>,
}

impl PlanLines {
    fn for_site(plan: &crate::planning::Forecast, known: impl Fn(f32, f32) -> bool) -> Self {
        let mut lines = Self::default();
        let point = |(x, z): (i32, i32)| Vec2::new(x as f32, z as f32);
        let seen = |p: Vec2| known(p.x, p.y);
        lines.ring.extend(
            plan.road
                .ring
                .iter()
                .map(|link| link.map(point))
                .filter(|link| link.iter().copied().all(seen)),
        );
        for pair in plan.road.path.windows(2) {
            let segment = [point(pair[0]), point(pair[1])];
            if segment.into_iter().all(seen) {
                lines.path.push(segment);
            }
        }
        // Small brass diamonds mark even a one-tile connection between rings.
        for (i, &tile) in plan.road.path.iter().enumerate() {
            if i == 0 || i + 1 == plan.road.path.len() {
                let p = point(tile);
                if seen(p) {
                    outline(&mut lines.path, p, 0.11);
                }
            }
        }
        if let Some(bonus) = &plan.improvement {
            for &(center, half) in &bonus.plots {
                outline(&mut lines.plots, center, half + 0.10);
            }
        }
        lines
    }
}

fn outline(lines: &mut Vec<[Vec2; 2]>, center: Vec2, h: f32) {
    let corners = [(-h, -h), (h, -h), (h, h), (-h, h)].map(|(x, z)| center + Vec2::new(x, z));
    for i in 0..4 {
        lines.push([corners[i], corners[(i + 1) % 4]]);
    }
}

pub(super) fn update_plan_marks(
    mut commands: Commands,
    placement: Res<BuildingPlacementState>,
    fog: Option<Res<crate::fog::FogOfWar>>,
    marks: Query<Entity, With<PlanMark>>,
    mut drawn: Local<PlanLines>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<super::LineMaterial>>,
) {
    let wanted = placement
        .forecast
        .as_ref()
        .map(|plan| {
            PlanLines::for_site(plan, |x, z| {
                fog.as_ref().is_none_or(|f| f.explored_near(x, z, 0))
            })
        })
        .unwrap_or_default();
    if *drawn == wanted && (!marks.is_empty() || placement.forecast.is_none()) {
        return;
    }
    *drawn = wanted;
    for e in &marks {
        commands.entity(e).despawn();
    }
    if drawn.path.is_empty() && drawn.plots.is_empty() && drawn.ring.is_empty() {
        return;
    }
    let material = materials.add(super::LineMaterial::default());
    for (lines, width, color) in [
        (&drawn.ring, 2.3, Color::srgba(1.0, 0.80, 0.39, 0.92)),
        (&drawn.path, 4.0, Color::srgb(1.0, 0.89, 0.56)),
        (&drawn.plots, 3.0, Color::srgb(0.62, 0.94, 0.70)),
    ] {
        if lines.is_empty() {
            continue;
        }
        for (offset, w, tint) in [
            (0.08, width + 3., Color::srgba(0.09, 0.07, 0.04, 0.65)),
            (0.09, width, color),
        ] {
            commands.spawn((
                PlanMark,
                Mesh2d(meshes.add(super::lines::ribbon(lines, w, tint))),
                MeshMaterial2d(material.clone()),
                Transform::from_xyz(0., 0., layers::GROUND_DECAL + offset),
            ));
        }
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

    const WORKSITES: [(BuildingType, shared::ResourceType, f32); 2] = [
        (BuildingType::Mine, shared::ResourceType::Stone, 7.),
        (BuildingType::LumberCamp, shared::ResourceType::Wood, 6.),
    ];

    fn worksite(kind: BuildingType, resource: shared::ResourceType) -> SimSession {
        use crate::dev_capture::{scene_piece, scene_player};
        use shared::{MapNode, WorkplaceState};

        let me = PlayerId::PLAYER_1;
        let mut player = scene_player(me, "ancient_age");
        player.resources.food = 300;
        player.resources.wood = 300;
        let mut snapshot = WorldSnapshot::new(1);
        snapshot.players.push(player);
        let town = EntityType::Building(BuildingType::TownCenter);
        snapshot
            .entities
            .push(scene_piece(EntityId(1), me, town, 0., 0.));
        let mut rival = scene_piece(
            EntityId(2),
            PlayerId::PLAYER_2,
            EntityType::Building(kind),
            13.,
            -5.,
        );
        rival.workplace = Some(WorkplaceState {
            resource,
            workers: 0,
            slots: if kind == BuildingType::Mine { 2 } else { 1 },
            city_boost: 0,
            nodes: vec![EntityId(3)],
        });
        snapshot.entities.push(rival);
        let node = |id, x, z| MapNode {
            id: EntityId(id),
            resource,
            position: [x, 0., z],
        };
        let info = crate::session::MatchInfo::new(
            crate::session::DEFAULT_SEED,
            &SkirmishSetup {
                map: shared::MapKind::Open,
                ..default()
            },
            (vec![node(3, 13., 0.), node(4, 10., 4.)], vec![]),
        );
        let mut game = SimSession {
            info: Some(info),
            ..default()
        };
        game.show(snapshot, true);
        game
    }

    #[test]
    fn worksite_ghost_separates_free_and_taken_nodes_even_at_the_range_limit() {
        let mut app = App::new();
        app.init_resource::<InputState>()
            .init_resource::<SelectionState>()
            .init_resource::<BuildingPlacementState>()
            .init_resource::<crate::game_state::PlayerCultures>()
            .add_systems(Update, update_placement_ghost);
        fn place(
            app: &mut App,
            kind: Option<BuildingType>,
            x: f32,
            z: f32,
        ) -> &BuildingPlacementState {
            app.world_mut().resource_mut::<InputState>().mouse_grid = Some(Vec2::new(x, z));
            app.world_mut()
                .resource_mut::<BuildingPlacementState>()
                .placing = kind;
            app.update();
            app.world().resource::<BuildingPlacementState>()
        }
        for (kind, resource, radius) in WORKSITES {
            app.insert_non_send(worksite(kind, resource));
            let building = Some(kind);
            // The two mouse positions snap to the range limit and half a tile beyond it.
            let edge = 13. - radius;
            let ghost = place(&mut app, building, edge - 0.2, 0.);
            assert_eq!(ghost.blocked, None);
            assert_eq!(ghost.claims, [EntityId(4)]);
            assert_eq!(ghost.claimed_nearby, [EntityId(3)]);
            assert!(ghost.forecast.is_some());
            let ghost = place(&mut app, building, edge - 0.3, 0.);
            assert!(ghost.claimed_nearby.is_empty());
            // Only the taken node is in range. There must be no projected income.
            let ghost = place(&mut app, building, 9., -4.);
            assert!(ghost.blocked.as_deref().unwrap().contains("unclaimed"));
            assert!(ghost.claims.is_empty() && ghost.forecast.is_none());
            assert_eq!(ghost.claimed_nearby, [EntityId(3)]);
            assert!(place(&mut app, None, 9., -4.).claimed_nearby.is_empty());
        }
    }

    #[test]
    fn taken_node_requires_exploration_and_sight_of_the_rival_worksite() {
        for (kind, resource, _) in WORKSITES {
            let game = worksite(kind, resource);
            let mut fog = crate::fog::FogOfWar::new(32, default(), default());
            let rival = (Vec2::new(13., -5.), 2.);
            let node = (Vec2::new(13., 0.), 2.);
            let taken = |fog: &crate::fog::FogOfWar| {
                let mut ids = Vec::new();
                collect_nearby_claims(
                    &game,
                    PlayerId::PLAYER_1,
                    kind,
                    IVec2::new(14, 0),
                    Some(fog),
                    &mut ids,
                );
                ids
            };
            fog.restamp(&[rival]);
            assert!(taken(&fog).is_empty());
            fog.restamp(&[node]);
            assert!(taken(&fog).is_empty());
            fog.restamp(&[rival]);
            assert_eq!(taken(&fog), [EntityId(3)]);
        }
    }

    #[test]
    fn placement_only_counts_ruins_the_viewer_remembers() {
        let mut game = session("classical_age", None);
        let me = PlayerId::PLAYER_1;
        let rival = PlayerId::PLAYER_2;
        let mut fog = crate::fog::FogOfWar::new(16, default(), default());
        game.current.as_mut().unwrap().ruins = vec![shared::Ruin {
            tile: (0, 0),
            pickup: None,
        }];
        let on_map = |game: &SimSession, player, fog: &crate::fog::FogOfWar| {
            occupants(game, player, Some(fog))
                .iter()
                .any(|o| o.kind == OccupantKind::Ruin)
        };
        assert!(!on_map(&game, me, &fog));
        fog.restamp(&[(Vec2::ZERO, 4.)]);
        assert!(on_map(&game, me, &fog));
        fog.restamp(&[]);
        game.current.as_mut().unwrap().ruins[0].pickup = Some(shared::Pickup {
            player: rival,
            tick: 4,
            food: 25,
            wood: 25,
            witnesses: shared::Ruin::seat(rival),
        });
        assert!(on_map(&game, me, &fog));
        assert!(!on_map(&game, rival, &fog));
    }

    #[test]
    fn the_ghost_gives_the_sims_reasons_for_a_wonder() {
        let gardens = BuildingType::HangingGardens;
        let anywhere = IVec2::new(0, 0);
        let me = PlayerId::PLAYER_1;
        assert_eq!(
            placement_problem(&session("ancient_age", None), me, gardens, anywhere, None)
                .as_deref(),
            Some("Needs the Classical Age")
        );
        assert_eq!(
            placement_problem(
                &session("classical_age", Some(gardens)),
                me,
                gardens,
                anywhere,
                None
            ),
            Some(shared::SiteProblem::WonderBuilt.describe())
        );
        // Someone else's wonder doesn't stop this one.
        let other = placement_problem(
            &session("classical_age", Some(BuildingType::Colossus)),
            me,
            gardens,
            anywhere,
            None,
        );
        assert_ne!(other, Some(shared::SiteProblem::WonderBuilt.describe()));
    }

    #[test]
    fn a_dockyard_replaces_your_wall_on_its_coast() {
        let mut session = SimSession::default();
        session.start_skirmish(
            crate::session::DEFAULT_TICK_RATE,
            9_001_337,
            // The wall and the dock share this exact stretch of beach.
            &SkirmishSetup {
                geography: shared::Geography::Original,
                ..Default::default()
            },
        );
        let me = PlayerId::PLAYER_1;
        let step = IVec2::new(shared::tile_grid_step(-37), shared::tile_grid_step(-148));
        // A dockyard costs 50 stone, and a skirmish starts with none.
        assert_eq!(
            placement_problem(&session, me, BuildingType::Dockyard, step, None).as_deref(),
            Some("Short by 50 stone")
        );
        session.current.as_mut().unwrap().players[0].resources.stone = 50;
        assert_eq!(
            placement_problem(&session, me, BuildingType::Dockyard, step, None),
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
        let blocked = Some("Move clear of buildings and resources".to_owned());
        for (kind, owner, expected) in [
            (BuildingType::Wall, me, None),
            (BuildingType::Gate, me, None),
            (BuildingType::Wall, PlayerId::PLAYER_2, blocked),
            (
                BuildingType::Barracks,
                me,
                Some("Overlaps your barracks".to_owned()),
            ),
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
                placement_problem(&session, me, BuildingType::Dockyard, step, None),
                expected,
                "{kind:?} owned by {owner:?}",
            );
        }
    }

    #[test]
    fn a_route_never_bridges_an_unexplored_tile() {
        let plan = crate::planning::Forecast {
            kind: BuildingType::Farm,
            city: None,
            growth: None,
            work: None,
            improvement: None,
            road: crate::planning::Approach {
                path: vec![(0, 0), (1, 0), (2, 0), (3, 0)],
                ring: vec![[(0, 0), (1, 0)]],
            },
        };
        let lines = PlanLines::for_site(&plan, |x, _| x != 1.);
        assert!(lines.ring.is_empty());
        assert!(lines.path.contains(&[Vec2::new(2., 0.), Vec2::new(3., 0.)]));
        assert!(lines
            .path
            .iter()
            .all(|s| s.iter().all(|p| p.x < 0.5) || s.iter().all(|p| p.x > 1.5)));
    }
}
