//! Medieval Chinese building study. Only installed for --miniatures=district.
use super::*;
use crate::overlays::{sync_team_layers, TeamLayer};
use crate::presentation::{sync_presentation, SimVisual};
use bevy::sprite::{Anchor, SpriteAlphaMode};
use std::collections::HashMap;

use BuildingType::{Barracks, Library, Stable, Temple, TownCenter, University};

// 4x4 halls sit on a half tile. All other lots are 3x3 on tile centres.
const LOTS: [(BuildingType, f32, f32); 6] = [
    (TownCenter, 2.5, 2.5),
    (Temple, -2., 6.),
    (Library, 7., -1.),
    (Barracks, -7., 1.),
    (Stable, -3., -3.),
    (University, 1., -8.),
];

const WALKERS: [(UnitType, f32); 5] = [
    (UnitType::Citizen, 0.),
    (UnitType::Scout, 5.),
    (UnitType::Merchant, 12.),
    (UnitType::Citizen, 23.),
    (UnitType::Citizen, 33.),
];

/// A figure eight on the roads around the paddock and town centre.
const CIRCUIT: f32 = 40.;
fn street_at(distance: f32) -> Vec2 {
    let d = distance.rem_euclid(CIRCUIT);
    match (d / 5.) as u8 {
        0 => Vec2::new(-5. + d, -5.),
        1 | 2 => Vec2::new(0., d - 10.),
        3 => Vec2::new(d - 15., 5.),
        4 => Vec2::new(5., 25. - d),
        5 | 6 => Vec2::new(30. - d, 0.),
        _ => Vec2::new(-5., 35. - d),
    }
}

pub(super) const SEATS: u32 = render::CLASSROOMS.len() as u32;

pub(super) fn set_class(world: &mut WorldSnapshot, count: u32) {
    let university = world.entities[..LOTS.len()]
        .iter_mut()
        .find(|entity| entity.entity_type == EntityType::Building(University))
        .expect("the district contains a university");
    let work = university
        .workplace
        .get_or_insert_with(|| shared::WorkplaceState {
            resource: shared::ResourceType::Knowledge,
            workers: 0,
            slots: SEATS,
            city_boost: 0,
            nodes: Vec::new(),
        });
    work.workers = count;
}

pub(super) fn scene() -> WorldSnapshot {
    let mut world = WorldSnapshot::new(100);
    let owner = PlayerId::PLAYER_1;
    let mut player = scene_player(owner, "medieval_age");
    player.researched_techs.push("scout_2".into());
    world.players.push(player);
    let mut add = |kind, x, z| {
        let id = EntityId(1 + world.entities.len() as u64);
        world.entities.push(scene_piece(id, owner, kind, x, z));
    };
    for (kind, x, z) in LOTS {
        add(EntityType::Building(kind), x, z);
    }
    for (kind, offset) in WALKERS {
        let p = street_at(offset);
        add(EntityType::Unit(kind), p.x, p.y);
    }
    for (x, z) in [(-8.75, 0.4), (-8.75, 1.65)] {
        let id = EntityId(1 + world.entities.len() as u64);
        let mut worker = scene_piece(id, owner, EntityType::Unit(UnitType::Citizen), x, z);
        worker.citizen = Some(shared::CitizenState {
            activity: shared::CitizenActivity::Building,
            building: Some(EntityId(4)),
            facing: Some([-7., 1.]),
        });
        world.entities.push(worker);
    }
    // Frame the settlement with the same groves that appear on the map.
    for (x, z) in [
        (-5., 8.),
        (-6.3, 7.7),
        (-6., 9.4),
        (-4., 10.),
        (-2., 10.8),
        (0., 11.),
        (1.7, 8.4),
        (3., 9.1),
        (4.6, 10.8),
        (5., 7.),
        (6.4, 7.4),
        (8.5, 7.),
        (8.5, 4.9),
        (10., 5.8),
        (9.6, 3.3),
        (11.3, 2.7),
        (11., 0.2),
        (11.5, -1.8),
        (9.6, -3.7),
        (8., -5.7),
        (6.5, -7.),
        (6.7, -8.8),
        (5., -9.5),
        (-9.9, 5.1),
        (-8.3, 4.7),
        (-10.7, 3.2),
        (-11.6, 1.8),
        (-12.2, 0.),
        (-12.6, -2.8),
        (-12.2, -4.8),
        (-10.2, -5.8),
        (-9., -7.3),
        (-8.8, -9.3),
        (-5.6, -12.4),
        (-4.3, -13.8),
        (-3.2, -13.9),
        (-1., -14.7),
        (3., -11.6),
        (-6.9, -10.5),
        (6.5, 2.8),
        (3., 6.5),
        (-5.9, 4.8),
        (4.6, -5.4),
    ] {
        let id = EntityId(1 + world.entities.len() as u64);
        let mut tree = scene_piece(
            id,
            owner,
            EntityType::ResourceNode(shared::ResourceType::Wood),
            x,
            z,
        );
        tree.owner = None;
        tree.health = None;
        world.entities.push(tree);
    }
    set_class(&mut world, SEATS);
    world
}

pub(super) fn animate(world: &mut WorldSnapshot, info: &MatchInfo, elapsed: f64) {
    for (piece, (kind, offset)) in world.entities[LOTS.len()..].iter_mut().zip(WALKERS) {
        let speed = info.unit_def_of(piece.owner, kind).unwrap().speed;
        let at = street_at((elapsed * f64::from(speed) % f64::from(CIRCUIT)) as f32 + offset);
        piece.position = [at.x, 0., at.y];
    }
}

#[derive(Resource)]
struct Baseline(HashMap<String, render::ArtSprite>);

#[derive(Component)]
struct Paper;

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup).add_systems(
        Update,
        compare
            .after(sync_presentation)
            .before(sync_team_layers)
            .run_if(in_state(GameState::InGame)),
    );
}

fn setup(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Baseline(render::district_baseline(&assets)));
    commands.spawn((
        Paper,
        Sprite::from_color(Color::srgb_u8(241, 230, 202), Vec2::splat(40000.)),
        Transform::from_xyz(0., 0., render::layers::GROUND_DECAL + 0.1),
        Visibility::Hidden,
    ));
}

// Use the same building entities, ground anchors and live units for both views.
// Change the base before sync_team_layers copies the anchor and dimensions.
#[allow(clippy::type_complexity)]
fn compare(
    street: Res<Street>,
    art: Res<render::ArtAssets>,
    original: Res<Baseline>,
    mut paper: Single<&mut Visibility, (With<Paper>, Without<SimVisual>, Without<TeamLayer>)>,
    mut roots: Query<
        (
            &SimVisual,
            &mut Sprite,
            &mut Anchor,
            &mut Visibility,
            Option<&Children>,
        ),
        Without<TeamLayer>,
    >,
    mut teams: Query<(&mut Sprite, &mut Visibility), (With<TeamLayer>, Without<SimVisual>)>,
) {
    let ink = street.outlines;
    let hidden = if ink {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    paper.set_if_neq(if ink {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    });
    for (visual, mut sprite, mut anchor, mut visibility, children) in &mut roots {
        let EntityType::Building(kind) = visual.kind else {
            if ink {
                visibility.set_if_neq(Visibility::Hidden);
            }
            continue;
        };
        let name = format!("{}_asian", render::building_art(kind));
        let Some(look) = (if street.original {
            original.0.get(&name)
        } else {
            art.sprite(&name)
        }) else {
            continue;
        };
        let color = if ink { Color::BLACK } else { Color::WHITE };
        if sprite.image != look.layers.base || sprite.color != color {
            sprite.image = look.layers.base.clone();
            sprite.custom_size = Some(look.size);
            sprite.color = color;
            // Cast shadows have alpha <= 0.45 in the art pipeline.
            sprite.alpha_mode = if ink {
                SpriteAlphaMode::Mask(0.5)
            } else {
                SpriteAlphaMode::Blend
            };
            *anchor = look.anchor;
        }
        if let Some(children) = children {
            for child in children.iter() {
                if let Ok((mut team, mut visible)) = teams.get_mut(child) {
                    visible.set_if_neq(hidden);
                    if let Some(image) = &look.layers.team {
                        if team.image != *image {
                            team.image = image.clone();
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn review_starts_full_and_cycles_through_each_class_size() {
        let mut street = Street::parse("miniatures=district").unwrap();
        let mut world = scene();
        assert_eq!(street.scholars, SEATS);
        for count in 0..=SEATS {
            street.advance_class();
            set_class(&mut world, street.scholars);
            let university = world
                .entities
                .iter()
                .find(|e| e.entity_type == EntityType::Building(University))
                .unwrap();
            assert_eq!(university.workplace.as_ref().unwrap().workers, count);
        }
    }

    #[test]
    fn six_buildings_and_a_clear_lane() {
        let snapshot = scene();
        assert!(snapshot.entities.windows(2).all(|p| p[0].id < p[1].id));
        for i in 0..=(CIRCUIT * 20.) as usize {
            let p = street_at(i as f32 / 20.);
            for (kind, x, z) in LOTS {
                let half = if kind == TownCenter { 2. } else { 1.5 };
                assert!(
                    (p - Vec2::new(x, z)).abs().max_element() >= half + 0.4,
                    "{kind:?} at {p}"
                );
            }
        }
    }
}
