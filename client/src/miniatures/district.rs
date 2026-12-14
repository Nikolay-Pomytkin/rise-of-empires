//! Scripted building comparisons, installed only for district previews.
use super::*;
use crate::overlays::{sync_team_layers, TeamLayer};
use crate::presentation::{sync_presentation, SimVisual};
use bevy::sprite::{Anchor, SpriteAlphaMode};
use std::collections::{HashMap, HashSet};

use BuildingType::{Barracks, Library, Stable, Temple, TownCenter, University};

/// A normal 4×4 centre, with the same six lots and camera across art sets.
/// The unsuffixed district is the separate, interactive 5×5 city study.
#[derive(Clone, Copy)]
pub(super) struct Quarter {
    pub title: &'static str,
    pub empire: &'static str,
    pub leader: &'static str,
    age: &'static str,
}

impl Quarter {
    pub(super) fn parse(key: &str) -> Option<Self> {
        let (culture, era) = match key {
            "industrial" | "modern" => ("european", key),
            _ => key.split_once('-').unwrap_or((key, "medieval")),
        };
        let (empire, leader) = match culture {
            "european" => ("french", "louis_xiv"),
            "mediterranean" => ("romans", "julius_caesar"),
            "asian" => ("chinese", "qin_shi_huang"),
            _ => return None,
        };
        let (title, age) = match era {
            "ancient" => ("Antiquity", "ancient_age"),
            "medieval" => ("Medieval", "medieval_age"),
            "industrial" => ("Industrial", "industrial_age"),
            "modern" => ("Modern", "modern_age"),
            _ => return None,
        };
        Some(Self {
            title,
            empire,
            leader,
            age,
        })
    }

    pub(super) fn scene(self) -> WorldSnapshot {
        let mut world = scene();
        let player = &mut world.players[0];
        *player = scene_player(player.id, self.age);
        if self.age != "ancient_age" {
            player.researched_techs.push("scout_2".into());
        }
        // A four-tile footprint has a half-tile centre.
        world.entities[0].position[0] += 0.5;
        world.entities[0].position[2] += 0.5;
        world
    }
}

pub(super) const CITY_SIDE: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Size {
    Small,
    Large,
    Major,
}

/// Vary the inputs independently while the whole street keeps its
/// medieval art. The real district starts with five distinct neighbours.
#[derive(Default)]
pub(super) struct Growth {
    era: u8,
    types: usize,
}

impl Growth {
    pub(super) fn from_scene(world: &WorldSnapshot, info: &MatchInfo) -> Self {
        let city = &world.entities[0];
        let owner = city.owner.unwrap();
        let types = world
            .entities
            .iter()
            .filter_map(|piece| {
                let EntityType::Building(kind) = piece.entity_type else {
                    return None;
                };
                if kind == TownCenter
                    || kind.is_wall()
                    || piece.construction.is_some()
                    || piece.owner != Some(owner)
                {
                    return None;
                }
                let claim =
                    info.territory()
                        .city_at(owner, piece.position[0], piece.position[2])?;
                (claim.id == city.id.0).then_some(kind)
            })
            .collect::<HashSet<_>>()
            .len();
        Self {
            era: info.era_of(Some(owner)),
            types,
        }
    }

    fn size(&self) -> Size {
        if self.era >= 3 && self.types >= 9 {
            Size::Major
        } else if self.era >= 2 && self.types >= 5 {
            Size::Large
        } else {
            Size::Small
        }
    }

    fn sprite(&self) -> &'static str {
        match self.size() {
            Size::Small => "city_small_asian",
            Size::Large => "city_large_asian",
            Size::Major => "city_major_asian",
        }
    }

    pub(super) fn cycle(&mut self) {
        (self.era, self.types) = match self.size() {
            Size::Small => (2, 5),
            Size::Large => (3, 9),
            Size::Major => (2, 4),
        };
    }

    pub(super) fn controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let name = match self.size() {
                Size::Small => "Small City",
                Size::Large => "Large City",
                Size::Major => "Major City",
            };
            if theme::atlas_button(ui, &format!("C  {name}"), egui::vec2(128., 32.), true).clicked()
            {
                self.cycle();
            }
            let age = match self.era {
                1 => "Ancient",
                2 => "Medieval",
                _ => "Industrial",
            };
            if theme::atlas_button(ui, age, egui::vec2(112., 32.), true).clicked() {
                self.era = self.era % 3 + 1;
            }
            if theme::atlas_button(ui, "-", egui::vec2(34., 32.), self.types > 0).clicked() {
                self.types = self.types.saturating_sub(1);
            }
            ui.colored_label(
                theme::palette::GOLD_BRIGHT,
                format!("{} building types", self.types),
            );
            if theme::atlas_button(ui, "+", egui::vec2(34., 32.), true).clicked() {
                self.types += 1;
            }
        });
    }
}

// All lots have odd sides and integer centre tiles.
const LOTS: [(BuildingType, f32, f32); 6] = [
    (TownCenter, 3., 3.),
    (Temple, -3., 6.),
    (Library, 8., -1.),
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

/// A figure eight with a five-tile loop around the stable and six around the city.
const CIRCUIT: f32 = 44.;
fn street_at(distance: f32) -> Vec2 {
    let d = distance.rem_euclid(CIRCUIT);
    if d < 5. {
        Vec2::new(-5. + d, -5.)
    } else if d < 16. {
        Vec2::new(0., d - 10.)
    } else if d < 22. {
        Vec2::new(d - 16., 6.)
    } else if d < 28. {
        Vec2::new(6., 28. - d)
    } else if d < 39. {
        Vec2::new(34. - d, 0.)
    } else {
        Vec2::new(-5., 39. - d)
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
        (5., 8.1),
        (6.4, 7.4),
        (8.5, 7.),
        (8.5, 4.9),
        (10., 5.8),
        (9.6, 3.3),
        (11.3, 2.7),
        (11.5, 0.2),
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
        (7.55, 2.8),
        (3., 7.7),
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
struct StudyArt(HashMap<String, render::ArtSprite>);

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

fn setup(mut commands: Commands, assets: Res<AssetServer>, street: Res<Street>) {
    let art = if street.quarter.is_none() {
        render::district_sprites(&assets)
    } else {
        HashMap::new()
    };
    commands.insert_resource(StudyArt(art));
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
    study: Res<StudyArt>,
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
        // Leave the match renderer in charge of normal culture and era
        // resolution. Only the original study replaces the underlying art.
        let replacement = if street.quarter.is_some() {
            None
        } else {
            let name = format!("{}_asian", render::building_art(kind));
            if street.original {
                study.0.get(&name)
            } else if kind == TownCenter {
                study.0.get(street.city.sprite())
            } else {
                art.sprite(&name)
            }
        };
        if let Some(look) = replacement {
            if sprite.image != look.layers.base {
                sprite.image = look.layers.base.clone();
                sprite.custom_size = Some(look.size);
                *anchor = look.anchor;
            }
        }
        let color = if ink { Color::BLACK } else { Color::WHITE };
        if sprite.color != color {
            sprite.color = color;
            // Cast shadows have alpha <= 0.45 in the art pipeline.
            sprite.alpha_mode = if ink {
                SpriteAlphaMode::Mask(0.5)
            } else {
                SpriteAlphaMode::Blend
            };
        }
        if let Some(children) = children {
            for child in children.iter() {
                if let Ok((mut team, mut visible)) = teams.get_mut(child) {
                    visible.set_if_neq(hidden);
                    if let Some(image) = replacement.and_then(|look| look.layers.team.as_ref()) {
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
    fn districts_show_the_requested_era_on_normal_lots() {
        assert!(Street::parse("miniatures=district")
            .unwrap()
            .quarter
            .is_none());
        assert!(Street::parse("miniatures=district-unknown").is_none());
        for (suffix, era) in [
            ("european-ancient", 1),
            ("asian-ancient", 1),
            ("mediterranean-ancient", 1),
            ("european", 2),
            ("mediterranean", 2),
            ("asian", 2),
            ("industrial", 3),
            ("mediterranean-industrial", 3),
            ("asian-industrial", 3),
            ("modern", 4),
            ("mediterranean-modern", 4),
            ("asian-modern", 4),
        ] {
            let quarter = Street::parse(&format!("miniatures=district-{suffix}"))
                .unwrap()
                .quarter
                .unwrap();
            let mut setup = GameSetupData::default();
            setup.select_empire(shared::EmpireId::new(quarter.empire));
            setup.select_leader(shared::LeaderId::new(quarter.leader));
            let mut info =
                MatchInfo::new(DEV_CAPTURE_SEED, &setup.skirmish_setup(), (vec![], vec![]));
            let world = quarter.scene();
            info.observe(&world);
            assert_eq!(info.era_of(Some(PlayerId::PLAYER_1)), era, "{suffix}");
            assert_eq!(info.buildings()[&(3, 3)].half, 2.0);
            assert_eq!(world.entities[0].position[0], 3.5);
            assert_eq!(world.entities[0].position[2], 3.5);
        }
    }

    #[test]
    fn city_growth_needs_both_age_and_diversity() {
        for (era, types, expected) in [
            (1, 9, Size::Small),
            (2, 4, Size::Small),
            (2, 5, Size::Large),
            (2, 9, Size::Large),
            (3, 8, Size::Large),
            (3, 9, Size::Major),
            (4, 10, Size::Major),
        ] {
            assert_eq!(Growth { era, types }.size(), expected);
        }
    }

    #[test]
    fn district_counts_finished_local_types_once_and_reserves_the_whole_lot() {
        let mut world = scene();
        let setup = GameSetupData::default().skirmish_setup();
        let mut info = MatchInfo::new(DEV_CAPTURE_SEED, &setup, (vec![], vec![]));
        assert_eq!(info.building_def(TownCenter).unwrap().footprint, 4);
        info.set_study_city_footprint(CITY_SIDE);
        info.observe(&world);
        for x in 1..=5 {
            for z in 1..=5 {
                assert_eq!(info.buildings()[&(x, z)].half, 2.5);
            }
        }
        let mut sample = Growth::from_scene(&world, &info);
        assert_eq!((sample.types, sample.size()), (5, Size::Large));
        for expected in [Size::Major, Size::Small, Size::Large] {
            sample.cycle();
            assert_eq!(sample.size(), expected);
        }
        // More of an existing type, walls, gates, foundations, other
        // owners and buildings outside the economic radius add nothing.
        for (kind, x, owner, construction) in [
            (Stable, 8., 1, None),
            (BuildingType::Wall, 8., 1, None),
            (BuildingType::Gate, 8., 1, None),
            (BuildingType::Farm, 8., 1, Some(0.5)),
            (BuildingType::Farm, 8., 2, None),
            (BuildingType::Farm, 21., 1, None),
        ] {
            let id = EntityId(world.entities.len() as u64 + 1);
            let mut site = scene_piece(id, PlayerId(owner), EntityType::Building(kind), x, 3.);
            site.construction = construction;
            world.entities.push(site);
        }
        assert_eq!(Growth::from_scene(&world, &info).types, 5);
        world.entities[1].construction = Some(0.5);
        assert_eq!(Growth::from_scene(&world, &info).size(), Size::Small);
    }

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
                let half = if kind == TownCenter {
                    CITY_SIDE as f32 / 2.
                } else {
                    1.5
                };
                assert!(
                    (p - Vec2::new(x, z)).abs().max_element() >= half + 0.4,
                    "{kind:?} at {p}"
                );
            }
        }
    }
}
