//! Circles on the ground for aircraft: how far an air base's squadrons
//! reach while a place is being chosen for them, what a raid would bomb
//! there, the place a selected base keeps covered and those its squadrons
//! are out to bomb, and how far an anti-air gun or a Destroyer's guns shoot,
//! selected or about to be built (and any rival's in sight, while a raid is
//! being aimed past it).

use std::f32::consts::TAU;

use bevy::ecs::system::NonSend;
use bevy::prelude::*;
use shared::{
    AirPhase, BuildingType, EntityId, EntitySnapshot, EntityType, PlayerId, WorldSnapshot,
    COVER_RADIUS, RAID_SPREAD,
};

use super::layers;
use super::lines::{ribbon, LineMaterial};
use crate::fog::FogOfWar;
use crate::input::{sorties, Armed, BuildingPlacementState, InputState, SelectionState};
use crate::iso::grid_to_screen;
use crate::session::{MatchInfo, SimSession};

/// Above the fog, since most of what a squadron reaches is under it, and
/// under the health bars.
const RING_Z: f32 = layers::OVERLAY - 0.06;
/// The length of a circle's straight pieces, in tiles, and the fewest and
/// most of them.
const PIECE: f32 = 1.2;
const PIECES: (usize, usize) = (48, 480);

/// What a circle is about, which is its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    /// As far as squadrons fly.
    Reach,
    /// What a raid bombs, or is on its way to bomb.
    Target,
    /// Where one looks for something to bomb, out of sight.
    Search,
    /// A place covered.
    Cover,
    /// As far as anti-air guns shoot.
    Guns,
}

impl About {
    fn colour(self) -> Color {
        match self {
            About::Reach => Color::srgb(0.98, 0.84, 0.45),
            About::Target | About::Search => Color::srgb(1.0, 0.34, 0.22),
            About::Cover => Color::srgb(0.47, 0.82, 1.0),
            About::Guns => Color::srgb(1.0, 0.62, 0.3),
        }
    }

    /// Drawn in dashes: where something might be, not where it is.
    fn dashed(self) -> bool {
        matches!(self, About::Search | About::Guns)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Circle {
    about: About,
    center: Vec2,
    radius: f32,
}

/// One circle on screen: a soft wide line under a bright one.
#[derive(Component)]
pub struct AirRing(Circle);

/// How far from its middle an anti-air gun of `owner`'s shoots.
fn guns_reach(
    info: &MatchInfo,
    snapshot: &WorldSnapshot,
    owner: PlayerId,
    kind: BuildingType,
) -> Option<f32> {
    let def = info.building_def(kind)?;
    let age = &snapshot
        .players
        .iter()
        .find(|p| p.id == owner)?
        .current_age
        .0;
    let gun = def.anti_air_for(|needed| info.tech_tree().age_reached(age, needed))?;
    Some(def.footprint as f32 / 2.0 + gun.range)
}

fn grid(entity: &EntitySnapshot) -> Vec2 {
    Vec2::new(entity.position[0], entity.position[2])
}

/// The circles to draw. `placing` is a building about to be laid, and where.
fn circles(
    (info, snapshot): (&MatchInfo, &WorldSnapshot),
    me: PlayerId,
    selected: &[EntityId],
    (armed, aim): (Option<Armed>, Option<&sorties::Aim>),
    placing: Option<(BuildingType, Vec2)>,
    fog: Option<&FogOfWar>,
) -> Vec<Circle> {
    let circle = |about, center, radius| Circle {
        about,
        center,
        radius,
    };
    let find = |id: EntityId| {
        let at = snapshot.entities.binary_search_by_key(&id, |e| e.id).ok()?;
        Some(&snapshot.entities[at])
    };
    let in_sight = |entity: &EntitySnapshot| {
        let at = grid(entity);
        fog.is_none_or(|fog| fog.shows(me, entity.owner, at.x, at.y))
    };
    let gun = |entity: &EntitySnapshot| {
        let reach = match entity.entity_type {
            EntityType::Building(kind) => guns_reach(info, snapshot, entity.owner?, kind)?,
            EntityType::Unit(unit) => info.unit_def_of(entity.owner, unit)?.flak?.range,
            EntityType::ResourceNode(_) => return None,
        };
        (entity.construction.is_none()).then(|| circle(About::Guns, grid(entity), reach))
    };
    let mut circles = Vec::new();
    if let Some((kind, at)) = placing {
        let reach = guns_reach(info, snapshot, me, kind);
        circles.extend(reach.map(|reach| circle(About::Guns, at, reach)));
    }
    circles.extend(
        selected
            .iter()
            .filter_map(|&id| find(id))
            .filter(|e| e.owner == Some(me))
            // One ship's; a fleet's would only be in each other's way.
            .filter(|_| selected.len() == 1)
            .filter_map(gun),
    );
    if let (Some(armed), Some(aim)) = (armed, aim) {
        circles.extend(
            aim.reach
                .iter()
                .map(|&(at, reach)| circle(About::Reach, at, reach)),
        );
        if armed == Armed::Raid {
            // Guns it would have to pass, as far as the player can see.
            circles.extend(
                snapshot
                    .entities
                    .iter()
                    .filter(|e| e.owner.is_some_and(|o| o != me && !o.is_neutral()))
                    .filter(|e| in_sight(e))
                    .filter_map(gun),
            );
        }
        if aim.over_map && aim.problem.is_none() {
            circles.push(match (armed, aim.target) {
                (Armed::Cover, _) => circle(About::Cover, aim.at, COVER_RADIUS),
                (_, Some((at, half))) => circle(About::Target, at, round_corners(half)),
                (_, None) => circle(About::Search, aim.at, RAID_SPREAD),
            });
        }
        return circles;
    }
    // At rest: what the selected bases' squadrons are about.
    for base in sorties::bases_of(snapshot, selected, me) {
        let cover = find(base).and_then(|e| e.air_base?.cover);
        circles.extend(cover.map(|at| circle(About::Cover, Vec2::from(at), COVER_RADIUS)));
        let raiders = snapshot
            .entities
            .iter()
            .filter_map(|e| e.air)
            .filter(|air| air.base == Some(base) && air.phase == AirPhase::Raiding);
        for air in raiders {
            // What they have found is told only once it can be seen. Until
            // then, where they were sent.
            let target = air.target.and_then(find).filter(|e| in_sight(e));
            let ring = match (target, air.place) {
                (Some(target), _) => {
                    let half = match target.entity_type {
                        EntityType::Building(kind) => info
                            .building_def(kind)
                            .map_or(0.5, |def| def.footprint as f32 / 2.0),
                        _ => 0.0,
                    };
                    circle(About::Target, grid(target), round_corners(half))
                }
                (None, Some(place)) => circle(About::Search, Vec2::from(place), RAID_SPREAD),
                (None, None) => continue,
            };
            if !circles.contains(&ring) {
                circles.push(ring);
            }
        }
    }
    circles
}

/// The radius of a circle that clears the corners of a building with this
/// much from its middle to its side.
fn round_corners(half: f32) -> f32 {
    half * 1.42 + 0.7
}

/// A circle about the origin, as pairs of grid points for `ribbon`.
fn pieces(radius: f32, dashed: bool) -> Vec<[Vec2; 2]> {
    let count = ((TAU * radius / PIECE) as usize).clamp(PIECES.0, PIECES.1);
    let point = |i: usize| Vec2::from_angle(TAU * i as f32 / count as f32) * radius;
    (0..count)
        .filter(|i| !dashed || i % 2 == 0)
        .map(|i| [point(i), point(i + 1)])
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub fn update_air_rings(
    mut commands: Commands,
    session: NonSend<SimSession>,
    selection: Res<SelectionState>,
    input: Res<InputState>,
    placement: Res<BuildingPlacementState>,
    fog: Option<Res<FogOfWar>>,
    mut drawn: Query<(Entity, &mut AirRing, &mut Transform)>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<LineMaterial>>,
) {
    let wanted = match (&session.info, &session.current) {
        (Some(info), Some(snapshot)) if !session.watching() => {
            let placing = placement.placing.zip(input.mouse_grid).map(|(kind, at)| {
                let step = super::placement_step(&session, Some(kind), at);
                (kind, step.as_vec2() / shared::GRID_STEPS as f32)
            });
            circles(
                (info, snapshot),
                selection.active_player,
                &selection.selected,
                (input.armed, input.aim.as_ref()),
                placing,
                fog.as_deref(),
            )
        }
        _ => Vec::new(),
    };
    // One that only moves keeps its mesh: the ring under the pointer does
    // every frame.
    let mut wanted = wanted.into_iter();
    let mut left: Vec<Circle> = Vec::new();
    for (entity, mut ring, mut place) in &mut drawn {
        match wanted.next() {
            Some(next) if (next.about, next.radius) == (ring.0.about, ring.0.radius) => {
                if next.center != ring.0.center {
                    place.translation = translation(next);
                    ring.0 = next;
                }
            }
            next => {
                commands.entity(entity).despawn();
                left.extend(next);
            }
        }
    }
    left.extend(wanted);
    for circle in left {
        let pieces = pieces(circle.radius, circle.about.dashed());
        let colour = circle.about.colour();
        let material = materials.add(LineMaterial::default());
        let mut line = |width, alpha| {
            (
                Mesh2d(meshes.add(ribbon(&pieces, width, colour.with_alpha(alpha)))),
                MeshMaterial2d(material.clone()),
            )
        };
        let (soft, bright) = (line(8.0, 0.2), line(2.6, 0.95));
        commands
            .spawn((
                AirRing(circle),
                soft,
                Transform::from_translation(translation(circle)),
            ))
            .with_child((bright, Transform::from_xyz(0.0, 0.0, 0.001)));
    }
}

fn translation(circle: Circle) -> Vec3 {
    grid_to_screen(circle.center.x, circle.center.y).extend(RING_Z)
}

/// Remove the circles when a match ends.
pub fn teardown_air_rings(mut commands: Commands, rings: Query<Entity, With<AirRing>>) {
    for ring in &rings {
        commands.entity(ring).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::{scene_piece, scene_player};
    use crate::input::sorties::tests::{airfield, squadron};
    use shared::UnitType;

    const ME: PlayerId = PlayerId(1);
    const RIVAL: PlayerId = PlayerId(2);

    fn info() -> MatchInfo {
        let setup = shared::SkirmishSetup {
            map: shared::MapKind::Open,
            ..default()
        };
        MatchInfo::new(1, &setup, default())
    }

    /// An airfield covering a place, with a squadron out on a raid; a gun of
    /// each player's, and what is being raided.
    fn world() -> WorldSnapshot {
        let mut world = WorldSnapshot::new(1);
        world.players = vec![
            scene_player(ME, "industrial_age"),
            scene_player(RIVAL, "modern_age"),
        ];
        let mut base = airfield(1, 0.);
        base.air_base.as_mut().unwrap().cover = Some([20., 5.]);
        let mut raider = squadron(2, 1, AirPhase::Raiding);
        let air = raider.air.as_mut().unwrap();
        (air.target, air.place) = (Some(EntityId(5)), Some([87., 0.]));
        let gun = EntityType::Building(BuildingType::AntiAirGun);
        world.entities = vec![
            base,
            raider,
            scene_piece(EntityId(3), ME, gun, 9., 0.),
            scene_piece(EntityId(4), RIVAL, gun, 80., 0.),
            scene_piece(
                EntityId(5),
                RIVAL,
                EntityType::Building(BuildingType::OilWell),
                90.,
                0.,
            ),
        ];
        world
    }

    fn shown(
        selected: &[u64],
        armed: Option<Armed>,
        aim: Option<sorties::Aim>,
        fog: Option<&FogOfWar>,
    ) -> Vec<(About, f32, f32)> {
        let selected: Vec<EntityId> = selected.iter().copied().map(EntityId).collect();
        circles(
            (&info(), &world()),
            ME,
            &selected,
            (armed, aim.as_ref()),
            None,
            fog,
        )
        .into_iter()
        .map(|c| (c.about, c.center.x, c.radius))
        .collect()
    }

    #[test]
    fn a_selected_base_shows_what_it_covers_and_what_it_is_raiding() {
        // The base, or the squadron that lives there.
        for selected in [1, 2] {
            let rings = shown(&[selected], None, None, None);
            assert_eq!(rings.len(), 2, "{rings:?}");
            assert_eq!(rings[0], (About::Cover, 20., COVER_RADIUS));
            assert_eq!((rings[1].0, rings[1].1), (About::Target, 90.));
        }
        assert!(shown(&[], None, None, None).is_empty());
        // Sent into the fog, they have found something. Not a word of it
        // before it can be seen: only where they were sent.
        let mut fog = FogOfWar::new(256, default(), default());
        let blind = shown(&[1], None, None, Some(&fog));
        assert_eq!(blind[1], (About::Search, 87., RAID_SPREAD));
        fog.restamp(&[(Vec2::new(90., 0.), 6.)]);
        let seen = shown(&[1], None, None, Some(&fog));
        assert_eq!((seen[1].0, seen[1].1), (About::Target, 90.));
    }

    #[test]
    fn a_gun_shows_its_reach_which_grows_with_the_age() {
        let mine = shown(&[3], None, None, None);
        assert_eq!(mine, [(About::Guns, 9., 1. + 9.)]);
        // A rival's says nothing when looked at.
        assert!(shown(&[4], None, None, None).is_empty());
        // About to be built.
        let at = Vec2::new(3., 0.);
        let placed = circles(
            (&info(), &world()),
            ME,
            &[],
            (None, None),
            Some((BuildingType::AntiAirGun, at)),
            None,
        );
        assert_eq!((placed.len(), placed[0].center), (1, at));
        let farm = Some((BuildingType::Farm, at));
        assert!(circles((&info(), &world()), ME, &[], (None, None), farm, None).is_empty());
    }

    #[test]
    fn a_destroyer_shows_how_far_its_guns_reach_aircraft() {
        let ship = |id, owner, x| {
            let warship = EntityType::Unit(UnitType::Warship);
            scene_piece(EntityId(id), owner, warship, x, 9.)
        };
        let mut world = world();
        world.players[0].researched_techs.push("galley_4".into());
        world.entities.push(ship(6, ME, 20.));
        world.entities.push(ship(7, ME, 25.));
        world.entities.push(ship(8, RIVAL, 70.));
        let guns = |world: &WorldSnapshot, selected: &[u64], armed| {
            let mut info = info();
            info.observe(world);
            let selected: Vec<EntityId> = selected.iter().copied().map(EntityId).collect();
            let aim = sorties::Aim::default();
            let armed = (armed, Some(&aim));
            circles((&info, world), ME, &selected, armed, None, None)
                .into_iter()
                .filter(|c| c.about == About::Guns)
                .map(|c| (c.center.x, c.radius))
                .collect::<Vec<_>>()
        };
        let data = sim::GameData::embedded();
        let destroyer = data.unit_defs.for_tier(UnitType::Warship, 4).unwrap();
        let reach = destroyer.flak.unwrap().range;
        // One that is selected, not a whole fleet.
        assert_eq!(guns(&world, &[6], None), [(20., reach)]);
        assert!(guns(&world, &[6, 7], None).is_empty());
        // A rival's is one to fly round, like a gun, once it is a Destroyer.
        assert_eq!(guns(&world, &[1], Some(Armed::Raid)), [(80., 12.)]);
        world.players[1].researched_techs.push("galley_4".into());
        assert_eq!(
            guns(&world, &[1], Some(Armed::Raid)),
            [(80., 12.), (70., reach)]
        );
        // Mine was an Ironclad before that.
        world.players[0].researched_techs.pop();
        assert!(guns(&world, &[6], None).is_empty());
    }

    #[test]
    fn choosing_a_target_shows_reach_guns_in_sight_and_the_target() {
        let aim = |target, problem| {
            Some(sorties::Aim {
                at: Vec2::new(88., 0.),
                over_map: true,
                reach: vec![(Vec2::ZERO, 90.)],
                target,
                problem,
                ..default()
            })
        };
        let well = Some((Vec2::new(90., 0.), 1.5));
        let about = |rings: Vec<(About, f32, f32)>| rings.iter().map(|r| r.0).collect::<Vec<_>>();
        let raid = shown(&[1], Some(Armed::Raid), aim(well, None), None);
        assert_eq!(raid[0], (About::Reach, 0., 90.));
        // The rival's gun shoots further: they are an age ahead.
        assert_eq!(raid[1], (About::Guns, 80., 1. + 11.));
        assert_eq!((raid[2].0, raid[2].1, raid.len()), (About::Target, 90., 3));
        // Out of sight it is not shown, nor told of.
        let fog = FogOfWar::new(256, default(), default());
        let dark = shown(&[1], Some(Armed::Raid), aim(None, None), Some(&fog));
        assert_eq!(about(dark), [About::Reach, About::Search]);
        // Nowhere it could go: only how far it reaches.
        let far = shown(
            &[1],
            Some(Armed::Raid),
            aim(None, Some("Out of reach")),
            Some(&fog),
        );
        assert_eq!(about(far), [About::Reach]);
        let cover = shown(&[1], Some(Armed::Cover), aim(None, None), None);
        assert_eq!(about(cover), [About::Reach, About::Cover]);
    }

    #[test]
    fn a_long_reach_is_still_round() {
        for radius in [1.5, 20., 90., 230.] {
            let whole = pieces(radius, false);
            // How far the middle of a piece falls inside the circle.
            let [a, b] = whole[0];
            assert!(radius - a.midpoint(b).length() < 0.05, "{radius}");
            assert!(pieces(radius, true).len() < whole.len());
        }
    }
}
