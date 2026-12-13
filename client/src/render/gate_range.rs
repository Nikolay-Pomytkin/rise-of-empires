//! Attack range of the selected gate, drawn when its upgrade card is open.
//!
//! A solid circle shows the current tier's reach. Until the first upgrade,
//! a dashed circle previews arrow slits.

use std::f32::consts::TAU;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{
    BuildingDef, BuildingType, EntityId, EntitySnapshot, EntityType, GateUpgrade, PlayerId,
    WorldSnapshot,
};

use super::borders::border_color;
use super::curved_walls::CurvedWallNetwork;
use super::layers;
use super::lines::{ribbon, LineMaterial};
use super::walls::tile_of;
use crate::input::SelectionState;
use crate::session::SimSession;

/// Points around the circle. Enough that a radius of several tiles still
/// reads as round after the isometric projection.
const SEGMENTS: usize = 96;
/// Segments drawn, then skipped, on the unupgraded preview.
const DASH: usize = 2;

/// Just under health bars, and above the fog. A gate sees 3 tiles; arrow
/// slits reach 6 or more from the walls, so most of the circle lies in
/// unexplored ground. Drawing here does not reveal that ground.
const RING_Z: f32 = layers::OVERLAY - 0.05;

/// What the current meshes were built for. Unchanged means the meshes stay.
#[derive(Clone, Copy, PartialEq, Debug)]
struct GateRangeSpec {
    center: Vec2,
    radius: f32,
    /// Dashed arrow-slit preview: nothing has been bought yet.
    preview: bool,
    owner: PlayerId,
}

/// The spec the current meshes were built from. `None` means nothing is drawn.
#[derive(Resource, Default)]
pub struct DrawnGateRange(Option<GateRangeSpec>);

/// Marker for the range meshes, so a change or a match teardown can remove them.
#[derive(Component)]
pub(super) struct GateRangeLine;

/// `id` in `snapshot`. Entities are kept in id order, so this is the same
/// binary search the rest of the client uses on a session snapshot.
fn entity_at(snapshot: &WorldSnapshot, id: EntityId) -> Option<&EntitySnapshot> {
    let index = snapshot
        .entities
        .binary_search_by_key(&id, |entity| entity.id)
        .ok()?;
    Some(&snapshot.entities[index])
}

/// The circle for the upgrade card: exactly one of `player`'s own entities
/// selected, and that entity a finished, settled gate. `smoothed_at` is the
/// curved network's tower position for a tile; without one, the gate's own
/// snapshot position is used.
fn gate_range_for_selection(
    snapshot: &WorldSnapshot,
    selected: &[EntityId],
    player: PlayerId,
    def: &BuildingDef,
    smoothed_at: impl FnOnce((i32, i32)) -> Option<Vec2>,
) -> Option<GateRangeSpec> {
    let mut owned = selected
        .iter()
        .filter_map(|&id| entity_at(snapshot, id))
        .filter(|entity| entity.owner == Some(player));
    let gate = owned.next()?;
    if gate.entity_type != EntityType::Building(BuildingType::Gate)
        || gate.construction.is_some()
        || gate.assimilating.is_some()
        || owned.next().is_some()
    {
        return None;
    }
    let (range, preview) = if let Some(attack) = def.highest_gate_attack(&gate.gate_upgrades) {
        (attack.range, false)
    } else {
        let arrows = def.gate_upgrade(GateUpgrade::Arrows)?;
        (arrows.attack.range, true)
    };
    // Half the footprint plus the reach: `from_walls` measures from the
    // square's edge, so along an axis the circle sits `range` tiles out.
    let radius = def.footprint as f32 * 0.5 + range;
    let center =
        smoothed_at(tile_of(gate)).unwrap_or(Vec2::new(gate.position[0], gate.position[2]));
    Some(GateRangeSpec {
        center,
        radius,
        preview,
        owner: player,
    })
}

/// Circle segments in grid space (pairs of points). `ribbon` projects them
/// onto the ground. A preview keeps every other run of [`DASH`] segments.
fn range_segments(center: Vec2, radius: f32, preview: bool) -> Vec<[Vec2; 2]> {
    let point = |i: usize| center + Vec2::from_angle(TAU * i as f32 / SEGMENTS as f32) * radius;
    (0..SEGMENTS)
        .filter(|i| !preview || (i / DASH) % 2 == 0)
        .map(|i| [point(i), point(i + 1)])
        .collect()
}

fn shown(
    session: &SimSession,
    selection: &SelectionState,
    network: &CurvedWallNetwork,
) -> Option<GateRangeSpec> {
    if selection.selected.is_empty() {
        return None;
    }
    let snapshot = session.current.as_ref()?;
    let def = session.info.as_ref()?.building_def(BuildingType::Gate)?;
    gate_range_for_selection(
        snapshot,
        &selection.selected,
        selection.active_player,
        def,
        |tile| network.gate_tower_pos(tile),
    )
}

/// Rebuild the ring when the selected gate, its tier, or its drawn centre changes.
#[allow(clippy::too_many_arguments)]
pub fn update_gate_range(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    network: Res<CurvedWallNetwork>,
    mut drawn: ResMut<DrawnGateRange>,
    lines: Query<Entity, With<GateRangeLine>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LineMaterial>>,
) {
    let spec = shown(&session, &selection, &network);
    if drawn.0 == spec {
        return;
    }
    for line in &lines {
        commands.entity(line).despawn();
    }
    drawn.0 = spec;
    let Some(spec) = spec else {
        return;
    };
    let segments = range_segments(spec.center, spec.radius, spec.preview);
    let team = border_color(spec.owner);
    // The preview is paler, so a dashed ring reads apart from a bought tier.
    let color = team.mix(&Color::WHITE, if spec.preview { 0.5 } else { 0.22 });
    let material = materials.add(LineMaterial::default());
    // A soft wide stroke under a bright core, stronger than a city border
    // so the ring still reads on grass and on the dark fog beyond sight.
    for (width, alpha, z) in [(7.0, 0.18, 0.0), (2.8, 1.0, 0.01)] {
        commands.spawn((
            GateRangeLine,
            Mesh2d(meshes.add(ribbon(&segments, width, color.with_alpha(alpha)))),
            MeshMaterial2d(material.clone()),
            Transform::from_xyz(0.0, 0.0, RING_Z + z),
        ));
    }
}

/// Remove the ring when a match ends, so the next match cannot keep it.
pub fn teardown_gate_range(
    mut commands: Commands,
    mut drawn: ResMut<DrawnGateRange>,
    lines: Query<Entity, With<GateRangeLine>>,
) {
    for line in &lines {
        commands.entity(line).despawn();
    }
    drawn.0 = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iso::{grid_to_screen, screen_to_grid, TILE_H, TILE_W};
    use shared::ResourceType;

    fn gate_def() -> BuildingDef {
        sim::GameData::embedded()
            .building_defs
            .for_type(BuildingType::Gate)
            .expect("gate")
            .clone()
    }

    fn gate(id: u64, x: f32, z: f32) -> EntitySnapshot {
        let mut entity = shared::MapNode {
            id: EntityId::new(id),
            resource: ResourceType::Wood,
            position: [x, 0.0, z],
        }
        .entity();
        entity.entity_type = EntityType::Building(BuildingType::Gate);
        entity.owner = Some(PlayerId::PLAYER_1);
        entity
    }

    fn show(
        entities: Vec<EntitySnapshot>,
        selected: &[u64],
        def: &shared::BuildingDef,
        smoothed: Option<Vec2>,
    ) -> Option<GateRangeSpec> {
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = entities;
        snapshot.entities.sort_by_key(|entity| entity.id);
        let selected: Vec<EntityId> = selected.iter().copied().map(EntityId::new).collect();
        gate_range_for_selection(&snapshot, &selected, PlayerId::PLAYER_1, def, |_| smoothed)
    }

    #[test]
    fn an_unupgraded_gate_previews_arrow_slit_reach_from_its_walls() {
        let def = gate_def();
        let arrows = def.gate_upgrade(GateUpgrade::Arrows).expect("arrow slits");
        let spec = show(vec![gate(5, 10.2, 4.4)], &[5], &def, None).expect("preview");
        let half = def.footprint as f32 * 0.5;
        assert!(spec.preview);
        assert_eq!(spec.center, Vec2::new(10.2, 4.4));
        assert!((spec.radius - (half + arrows.attack.range)).abs() < 1e-4);
        let dashed = range_segments(spec.center, spec.radius, true);
        let solid = range_segments(spec.center, spec.radius, false);
        assert_eq!(solid.len(), SEGMENTS);
        assert_eq!(dashed.len(), SEGMENTS / 2);
        assert_ne!(dashed[DASH - 1][1], dashed[DASH][0]);
    }

    #[test]
    fn the_solid_circle_uses_the_highest_purchased_tier() {
        let def = gate_def();
        let half = def.footprint as f32 * 0.5;
        let mut fitted = gate(1, 0.0, 0.0);
        fitted.gate_upgrades = vec![GateUpgrade::MachineGuns, GateUpgrade::Arrows];
        let spec = show(vec![fitted], &[1], &def, None).expect("solid");
        let best = def
            .highest_gate_attack(&[GateUpgrade::MachineGuns, GateUpgrade::Arrows])
            .expect("highest");
        let arrows = def.gate_upgrade(GateUpgrade::Arrows).unwrap().attack.range;
        assert!(!spec.preview);
        assert!(best.range > arrows);
        assert!((spec.radius - (half + best.range)).abs() < 1e-4);
        assert_eq!(
            range_segments(spec.center, spec.radius, false).len(),
            SEGMENTS
        );

        let mut mid = gate(2, 1.0, 1.0);
        mid.gate_upgrades = vec![GateUpgrade::Arrows, GateUpgrade::Crossbows];
        let spec = show(vec![mid], &[2], &def, None).expect("crossbows");
        let crossbows = def
            .gate_upgrade(GateUpgrade::Crossbows)
            .unwrap()
            .attack
            .range;
        assert!(!spec.preview);
        assert!((spec.radius - (half + crossbows)).abs() < 1e-4);
    }

    #[test]
    fn the_circle_shows_only_for_one_own_finished_settled_gate() {
        let def = gate_def();
        let own = gate(5, 3.0, 4.0);
        assert!(show(vec![own.clone()], &[5], &def, None).is_some());
        // Looked up by id, not by its place in the list.
        let mut earlier = gate(1, 0.0, 0.0);
        earlier.entity_type = EntityType::Building(BuildingType::Wall);
        let mut later = gate(9, 8.0, 8.0);
        later.entity_type = EntityType::Building(BuildingType::Wall);
        let spec = show(vec![earlier, own.clone(), later], &[5], &def, None).expect("by id");
        assert_eq!(spec.center, Vec2::new(3.0, 4.0));

        assert!(show(vec![], &[5], &def, None).is_none(), "gate lost");
        assert!(
            show(vec![own.clone()], &[], &def, None).is_none(),
            "deselected"
        );
        assert!(show(vec![own.clone(), gate(6, 1.0, 1.0)], &[5, 6], &def, None).is_none());

        let mut wall = own.clone();
        wall.entity_type = EntityType::Building(BuildingType::Wall);
        assert!(show(vec![wall], &[5], &def, None).is_none());

        let mut site = own.clone();
        site.construction = Some(0.4);
        assert!(show(vec![site], &[5], &def, None).is_none());

        let mut settling = own.clone();
        settling.assimilating = Some(12);
        assert!(show(vec![settling], &[5], &def, None).is_none());

        let mut rival = gate(6, 1.0, 1.0);
        rival.owner = Some(PlayerId::PLAYER_2);
        assert!(show(vec![rival.clone()], &[6], &def, None).is_none());
        // A rival beside it does not hide the card, so it does not hide the ring.
        assert!(show(vec![own.clone(), rival], &[5, 6], &def, None).is_some());

        let mut bare = def.clone();
        bare.gate_upgrades.clear();
        assert!(show(vec![own], &[5], &bare, None).is_none());
    }

    #[test]
    fn the_circle_follows_the_smoothed_gate_and_the_ground_projection() {
        let def = gate_def();
        let smoothed = Vec2::new(10.05, 4.15);
        let mut snapshot = WorldSnapshot::new(0);
        snapshot.entities = vec![gate(5, 10.2, 4.4)];
        let mut asked = None;
        let spec = gate_range_for_selection(
            &snapshot,
            &[EntityId::new(5)],
            PlayerId::PLAYER_1,
            &def,
            |tile| {
                asked = Some(tile);
                Some(smoothed)
            },
        )
        .expect("smoothed");
        // 10.2, 4.4 is the gate's tile (10, 4). The ring is centred on the curve.
        assert_eq!(asked, Some((10, 4)));
        assert_eq!(spec.center, smoothed);
        assert_ne!(spec.center, Vec2::new(10.0, 4.0));
        assert_ne!(spec.center, Vec2::new(10.2, 4.4));

        let segments = range_segments(spec.center, spec.radius, false);
        let origin = grid_to_screen(spec.center.x, spec.center.y);
        for [a, b] in &segments {
            assert!((a.distance(spec.center) - spec.radius).abs() < 1e-3);
            assert!((b.distance(spec.center) - spec.radius).abs() < 1e-3);
            let back = screen_to_grid(grid_to_screen(a.x, a.y));
            assert!(back.distance(*a) < 1e-3, "{back:?} {a:?}");
        }
        let screen_r = |dir: Vec2| {
            let p = spec.center + dir.normalize() * spec.radius;
            grid_to_screen(p.x, p.y).distance(origin)
        };
        // The ground diagonals are the ellipse's axes. A screen-space circle
        // would keep this ratio at 1.
        let ratio = screen_r(Vec2::new(1.0, -1.0)) / screen_r(Vec2::new(1.0, 1.0));
        assert!(
            (ratio - TILE_W / TILE_H).abs() < 1e-3,
            "projected ground circle, got {ratio}"
        );
    }

    #[test]
    fn the_ring_is_drawn_above_the_fog() {
        assert!(RING_Z > layers::FOG);
        assert!(RING_Z > layers::ABOVE_FOG);
        assert!(RING_Z < layers::OVERLAY);
    }
}
