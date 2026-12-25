//! Drawing alike things in one go.
//!
//! The map is drawn from back to front. The engine draws neighbours in that
//! order in one go if they are alike: the same mesh, material and pipeline.
//! On a crowded map they hardly ever are. A soldier's shadow, the soldier and
//! his team colours come before the next soldier's shadow, and a tree's
//! shadow and the tree before the next tree's. So nearly everything was a
//! draw of its own, and each draw costs a page some thirty calls to the
//! browser.
//!
//! But which of two things is drawn first only matters where they overlap.
//! [`gather`] puts each thing with others of its kind as long as nothing it
//! overlaps changes places with it. The picture is the same to the pixel.
//!
//! It goes by what the engine compares when it joins draws, and works on the
//! engine's own list. Nothing else needs to know of it.

use std::any::TypeId;

use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::VisibleEntities;
use bevy::core_pipeline::core_2d::Transparent2d;
use bevy::math::{FloatOrd, Vec3A};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::material_bind_groups::MaterialBindGroupIndex;
use bevy::render::render_phase::{DrawFunctionId, ViewSortedRenderPhases};
use bevy::render::render_resource::CachedRenderPipelineId;
use bevy::render::view::ExtractedView;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::sprite_render::RenderMesh2dInstances;

use super::sheets::Dealt;

pub(super) struct BatchesPlugin;

impl Plugin for BatchesPlugin {
    fn build(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        render_app
            .init_resource::<Places>()
            .add_systems(ExtractSchedule, note_places)
            .add_systems(
                Render,
                gather
                    .after(RenderSystems::Queue)
                    .before(RenderSystems::PhaseSort),
            );
    }
}

/// How far beyond its rectangle a thing may be drawn, in world px: trees
/// and flags lean out of theirs in the wind (`wind.wesl`), and what lies on
/// its edge may touch the pixel beyond.
const MARGIN: f32 = 5.0;
/// The same for units, which don't lean.
const UNIT_MARGIN: f32 = 1.0;

/// The side of a [`Grid`]'s cells, in world px: about as wide as a soldier.
const CELL: f32 = 32.0;

/// Where on the map everything in view is drawn.
#[derive(Resource, Default)]
struct Places {
    /// By the entity's index, with the frame they were noted in.
    rects: Vec<(u32, Rect)>,
    frame: u32,
}

impl Places {
    fn note(&mut self, entity: Entity, rect: Rect) {
        let index = entity.index_u32() as usize;
        if index >= self.rects.len() {
            self.rects.resize(index + 1, (0, Rect::EMPTY));
        }
        self.rects[index] = (self.frame, rect);
    }

    /// `None` if it isn't known, so it might be anywhere.
    fn of(&self, entity: Entity) -> Option<Rect> {
        let &(frame, rect) = self.rects.get(entity.index_u32() as usize)?;
        (frame == self.frame).then_some(rect)
    }
}

/// The rectangle a thing of these `bounds` is drawn in. A unit is only in the
/// part `shown` of its own.
fn place(bounds: &Aabb, shown: Option<Rect>, transform: &GlobalTransform) -> Rect {
    let (center, half, margin) = match shown {
        Some(shown) => (shown.center(), shown.half_size(), UNIT_MARGIN),
        None => (
            bounds.center.truncate(),
            bounds.half_extents.truncate(),
            MARGIN,
        ),
    };
    let affine = transform.affine();
    let center = affine.transform_point3(center.extend(0.0)).truncate();
    let half = affine.matrix3.abs() * Vec3A::from(half.extend(0.0));
    Rect::from_center_half_size(center, half.truncate()).inflate(margin)
}

/// Note where everything in view is.
fn note_places(
    mut places: ResMut<Places>,
    cameras: Extract<Query<&VisibleEntities, With<Camera2d>>>,
    things: Extract<Query<(&Aabb, Option<&Dealt>, &GlobalTransform)>>,
) {
    places.frame = places.frame.wrapping_add(1);
    for visible in &cameras {
        for &entity in visible.get(TypeId::of::<Mesh2d>()) {
            if let Ok((bounds, unit, transform)) = things.get(entity) {
                let shown = unit.and_then(Dealt::shown);
                places.note(entity, place(bounds, shown, transform));
            }
        }
    }
}

/// The part of the world that `view` shows.
fn seen(view: &ExtractedView) -> Rect {
    let world_from_clip = view.world_from_view.to_matrix() * view.clip_from_view.inverse();
    let corner = |at: Vec2| world_from_clip.project_point3(at.extend(0.5)).truncate();
    Rect::from_corners(corner(Vec2::NEG_ONE), corner(Vec2::ONE))
}

/// What has to be the same for the engine to draw things in one go
/// (`batch_and_prepare_sorted_render_phase`).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Kind {
    pipeline: CachedRenderPipelineId,
    draw: DrawFunctionId,
    mesh: AssetId<Mesh>,
    material: MaterialBindGroupIndex,
}

/// Decides what goes with what. It is given everything from back to front.
struct Gathering<K> {
    /// The batches so far, in the order they will be drawn: how many are in
    /// each, and the last one before it of the same kind.
    batches: Vec<(u32, Option<u32>)>,
    /// The last batch of each kind.
    latest: HashMap<K, u32>,
    grid: Grid,
}

/// Which batch was the last to draw something in each part of the view. A
/// thing that shares a cell with another may overlap it.
#[derive(Default)]
struct Grid {
    corner: Vec2,
    size: UVec2,
    /// One more than the batch's number: nought where there is nothing yet.
    cells: Vec<u32>,
}

impl Grid {
    fn clear(&mut self, view: Rect) {
        self.corner = view.min;
        self.size = (view.size() / CELL).ceil().as_uvec2().max(UVec2::ONE);
        self.cells.clear();
        self.cells.resize((self.size.x * self.size.y) as usize, 0);
    }

    /// The rows of cells that `rect` lies in. What lies beyond the edge of
    /// the view counts for the cells along it.
    fn rows(&mut self, rect: Option<Rect>) -> impl Iterator<Item = &mut [u32]> {
        let last = self.size - 1;
        let cell = |at: Vec2| {
            let at = ((at - self.corner) / CELL).max(Vec2::ZERO);
            at.as_uvec2().min(last)
        };
        let (from, to) = rect.map_or((UVec2::ZERO, last), |rect| (cell(rect.min), cell(rect.max)));
        let width = self.size.x as usize;
        self.cells
            .chunks_exact_mut(width)
            .take(to.y as usize + 1)
            .skip(from.y as usize)
            .map(move |row| &mut row[from.x as usize..=to.x as usize])
    }
}

impl<K> Default for Gathering<K> {
    fn default() -> Self {
        Self {
            batches: Vec::new(),
            latest: HashMap::default(),
            grid: Grid::default(),
        }
    }
}

impl<K: Copy + Eq + std::hash::Hash> Gathering<K> {
    fn clear(&mut self, view: Rect) {
        self.batches.clear();
        self.latest.clear();
        self.grid.clear(view);
    }

    /// The batch for the next thing: the first of its `kind` that isn't
    /// drawn before anything it may overlap.
    fn add(&mut self, kind: K, rect: Option<Rect>) -> u32 {
        let below = self
            .grid
            .rows(rect)
            .filter_map(|row| row.iter().copied().max())
            .max()
            .unwrap_or(0);
        let mut found = None;
        let mut next = self.latest.get(&kind).copied();
        while let Some(batch) = next.filter(|batch| batch + 1 >= below) {
            found = Some(batch);
            next = self.batches[batch as usize].1;
        }
        let batch = found.unwrap_or_else(|| {
            let batch = self.batches.len() as u32;
            let before = self.latest.insert(kind, batch);
            self.batches.push((0, before));
            batch
        });
        self.batches[batch as usize].0 += 1;
        for row in self.grid.rows(rect) {
            row.fill(batch + 1);
        }
        batch
    }
}

/// What [`gather`] works with, kept for its room in memory.
#[derive(Default)]
struct Workspace {
    /// The depth of everything, its entity's index and its number in the
    /// engine's list, from back to front.
    order: Vec<(FloatOrd, u32, u32)>,
    /// The batch of each, in that order.
    batch: Vec<u32>,
    gathering: Gathering<Kind>,
}

/// Arrange everything on the map so that alike things that may be drawn one
/// after the other are.
///
/// This also draws everything at the depth it is at now. The engine notes it
/// when a sprite is given a material and not again: enough while every new
/// frame of an animation is a new material, but a unit walking on in the same
/// one would stay behind what it has passed.
fn gather(
    mut phases: ResMut<ViewSortedRenderPhases<Transparent2d>>,
    views: Query<&ExtractedView>,
    instances: Res<RenderMesh2dInstances>,
    places: Res<Places>,
    mut workspace: Local<Workspace>,
) {
    let Workspace {
        order,
        batch,
        gathering,
    } = &mut *workspace;
    for view in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        let items = &mut phase.items;
        order.clear();
        order.extend(items.values().enumerate().map(|(number, item)| {
            let depth = instances.get(&item.entity.1).map_or(item.sort_key, |it| {
                FloatOrd(it.transforms.world_from_local.translation.z)
            });
            (depth, item.entity.1.id().index_u32(), number as u32)
        }));
        // Two at one depth always lie the same way.
        order.sort_unstable();
        if crate::measure::off("order") {
            for &(depth, _, number) in order.iter() {
                items[number as usize].sort_key = depth;
            }
            continue;
        }
        if crate::measure::off("gather") {
            for (place, &(_, _, number)) in order.iter().enumerate() {
                items[number as usize].sort_key = FloatOrd(place as f32);
            }
            continue;
        }

        gathering.clear(seen(view));
        batch.clear();
        for &(_, _, number) in order.iter() {
            let item = &items[number as usize];
            let entity = item.entity.1;
            let instance = instances.get(&entity);
            let kind = Kind {
                pipeline: item.pipeline,
                draw: item.draw_function,
                mesh: instance.map_or(AssetId::default(), |it| it.mesh_asset_id),
                material: instance
                    .map_or_else(Default::default, |it| it.material_bindings_index.group),
            };
            batch.push(gathering.add(kind, places.of(entity.id())));
        }

        // Where each batch begins, once those before it are drawn.
        let mut begins = 0;
        for (count, _) in &mut gathering.batches {
            (*count, begins) = (begins, begins + *count);
        }
        for (&(_, _, number), &batch) in order.iter().zip(batch.iter()) {
            let place = &mut gathering.batches[batch as usize].0;
            items[number as usize].sort_key = FloatOrd(*place as f32);
            *place += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_phase::PhaseItemExtraIndex;
    use bevy::render::sync_world::MainEntity;
    use bevy::sprite_render::{Mesh2dTransforms, RenderMesh2dInstance};

    const VIEW: Rect = Rect {
        min: Vec2::new(-720.0, -450.0),
        max: Vec2::new(720.0, 450.0),
    };

    /// The batch of each of `things`, given from back to front.
    fn batches(things: &[(u8, Option<Rect>)]) -> Vec<u32> {
        let mut gathering = Gathering::default();
        gathering.clear(VIEW);
        things
            .iter()
            .map(|&(kind, rect)| gathering.add(kind, rect))
            .collect()
    }

    fn at(x: f32, y: f32, size: Vec2) -> Option<Rect> {
        Some(Rect::from_center_size(Vec2::new(x, y), size))
    }

    #[test]
    fn what_overlaps_keeps_its_order_and_alike_things_come_together() {
        let mut seed = 7_u32;
        let mut random = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % most
        };
        let mut most_saved = 0.0_f32;
        for scene in 0..40 {
            let things: Vec<(u8, Option<Rect>)> = (0..400)
                .map(|_| {
                    let kind = random(2 + scene % 9) as u8;
                    // Some reach out of the view, a few cover all of it, and
                    // of some nobody knows where they are.
                    let size = match random(60) {
                        0 => return (kind, None),
                        1 => Vec2::new(2000.0, 1000.0),
                        n => Vec2::new(8.0 + n as f32 * 1.5, 70.0 - n as f32),
                    };
                    let (x, y) = (random(1600) as f32, random(1000) as f32);
                    (kind, at(x - 800.0, y - 500.0, size))
                })
                .collect();
            let batch = batches(&things);
            for (i, (kind, rect)) in things.iter().enumerate() {
                for (j, (other, below)) in things[..i].iter().enumerate() {
                    if batch[i] == batch[j] {
                        assert_eq!(kind, other);
                    }
                    let apart = rect.zip(*below).is_some_and(|(a, b)| {
                        let shared = a.intersect(b);
                        shared.is_empty()
                    });
                    assert!(apart || batch[j] <= batch[i], "{j} lies under {i}");
                }
            }
            let draws = batch.iter().max().unwrap() + 1;
            let before = 1 + things.windows(2).filter(|w| w[0].0 != w[1].0).count();
            assert!(draws as usize <= before, "{draws} for {before}");
            most_saved = most_saved.max(before as f32 / draws as f32);
        }
        assert!(most_saved > 2.0, "{most_saved}");
    }

    const SHADOW: u8 = 0;
    const BODY: u8 = 1;
    const COLOURS: u8 = 2;

    fn soldier(x: f32, y: f32) -> [(u8, Option<Rect>); 3] {
        let size = Vec2::new(40.0, 60.0);
        [
            (SHADOW, at(x, y, Vec2::new(60.0, 30.0))),
            (BODY, at(x, y + 25.0, size)),
            (COLOURS, at(x, y + 25.0, size)),
        ]
    }

    #[test]
    fn soldiers_apart_are_three_draws_and_in_ranks_three_a_rank() {
        let apart: Vec<_> = (0..12)
            .flat_map(|n| soldier(-600.0 + 100.0 * n as f32, 30.0 - 2.0 * n as f32))
            .collect();
        assert_eq!(batches(&apart).into_iter().max(), Some(2));

        // Each rank stands in front of the one behind, shadows on its feet.
        let ranks: Vec<_> = (0..5)
            .flat_map(|rank| (0..12).map(move |file| (rank, file)))
            .flat_map(|(rank, file)| {
                soldier(-600.0 + 100.0 * file as f32, 200.0 - 15.0 * rank as f32)
            })
            .collect();
        assert_eq!(batches(&ranks).into_iter().max(), Some(3 * 5 - 1));
    }

    #[test]
    fn nothing_passes_what_may_be_anywhere() {
        let spot = |x| at(x, 0.0, Vec2::splat(20.0));
        let fog = [
            (BODY, spot(-300.0)),
            (SHADOW, None),
            (BODY, spot(300.0)),
            (BODY, spot(0.0)),
        ];
        assert_eq!(batches(&fog), [0, 1, 2, 2]);
        // Nor what lies beyond the edge of the view, all of which counts as
        // lying along it.
        let edge = [
            (BODY, spot(5000.0)),
            (SHADOW, spot(5040.0)),
            (BODY, spot(5080.0)),
        ];
        assert_eq!(batches(&edge), [0, 1, 2]);
    }

    /// The engine's list as it is drawn, from what was put in it.
    fn drawn(things: &[(u32, f32, Vec2)]) -> Vec<usize> {
        let mut world = World::new();
        let retained_view_entity = bevy::render::view::RetainedViewEntity::new(
            MainEntity::from(Entity::PLACEHOLDER),
            None,
            0,
        );
        let size = VIEW.size();
        world.spawn(ExtractedView {
            retained_view_entity,
            clip_from_view: Mat4::from_scale(Vec3::new(2.0 / size.x, 2.0 / size.y, 0.001)),
            world_from_view: GlobalTransform::default(),
            clip_from_world: None,
            target_format: bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
            viewport: UVec4::new(0, 0, 1440, 900),
            color_grading: default(),
            invert_culling: false,
        });
        let mut phases = ViewSortedRenderPhases::<Transparent2d>::default();
        let mut instances = RenderMesh2dInstances::default();
        let mut places = Places {
            frame: 1,
            ..default()
        };
        let phase = phases.entry(retained_view_entity).or_default();
        let entities: Vec<Entity> = (1..=things.len() as u32)
            .map(|index| Entity::from_raw_u32(index).unwrap())
            .collect();
        for (&entity, &(material, depth, spot)) in entities.iter().zip(things) {
            let transform = GlobalTransform::from_translation(spot.extend(depth));
            let bounds = Aabb {
                center: Vec3::ZERO.into(),
                half_extents: Vec3::new(20.0, 20.0, 0.0).into(),
            };
            places.note(entity, place(&bounds, None, &transform));
            let mut material_bindings_index =
                bevy::render::material_bind_groups::MaterialBindingId::default();
            material_bindings_index.group = material.into();
            instances.insert(
                entity.into(),
                RenderMesh2dInstance {
                    transforms: Mesh2dTransforms {
                        world_from_local: transform.affine().into(),
                        flags: 0,
                    },
                    material_bindings_index,
                    mesh_asset_id: AssetId::default(),
                    automatic_batching: true,
                    tag: 0,
                },
            );
            phase.add_retained(Transparent2d {
                // As deep as it was when it was given its material.
                sort_key: FloatOrd(0.0),
                entity: (Entity::PLACEHOLDER, entity.into()),
                pipeline: CachedRenderPipelineId::INVALID,
                draw_function: DrawFunctionId(0),
                batch_range: 0..1,
                extracted_index: usize::MAX,
                extra_index: PhaseItemExtraIndex::None,
                indexed: true,
            });
        }
        world.insert_resource(phases);
        world.insert_resource(instances);
        world.insert_resource(places);
        world.run_system_cached(gather).unwrap();
        let mut phases = world.resource_mut::<ViewSortedRenderPhases<Transparent2d>>();
        let phase = phases.get_mut(&retained_view_entity).unwrap();
        phase.sort();
        let order = phase.items.values().map(|item| item.entity.1.id());
        order
            .map(|entity| entities.iter().position(|&it| it == entity).unwrap())
            .collect()
    }

    #[test]
    fn the_engine_draws_what_is_alike_together_and_the_nearer_over_the_farther() {
        let far = Vec2::new(-400.0, 0.0);
        let near = Vec2::new(400.0, 0.0);
        // Two pairs far from each other, each of a body and its colours.
        let pairs = [(5, 2.0, far), (6, 2.1, far), (5, 2.2, near), (6, 2.3, near)];
        assert_eq!(drawn(&pairs), [0, 2, 1, 3]);
        // On top of each other nothing changes places, whatever order they
        // were put in the list.
        let heap = [
            (6, 2.3, near),
            (5, 2.0, near),
            (5, 2.2, near),
            (6, 2.1, near),
        ];
        assert_eq!(drawn(&heap), [1, 3, 2, 0]);
        // At one depth, they lie in the order of their entities.
        let level = [(6, 2.0, near), (5, 2.0, near), (6, 2.0, near)];
        assert_eq!(drawn(&level), [0, 1, 2]);
    }

    #[test]
    fn places_are_those_of_this_frame() {
        let mut places = Places {
            frame: 4,
            ..default()
        };
        let entity = Entity::from_raw_u32(9).unwrap();
        assert_eq!(places.of(entity), None);
        let bounds = Aabb {
            center: Vec3::new(0.0, 10.0, 0.0).into(),
            half_extents: Vec3::new(4.0, 10.0, 0.0).into(),
        };
        let transform = Transform::from_xyz(100.0, 50.0, 5.0).with_scale(Vec3::new(2.0, 1.0, 1.0));
        places.note(entity, place(&bounds, None, &transform.into()));
        let rect = Rect::new(92.0, 50.0, 108.0, 70.0).inflate(MARGIN);
        assert_eq!(places.of(entity), Some(rect));
        // A unit is where anything of it shows.
        let shown = Some(Rect::new(-1.0, 4.0, 3.0, 8.0));
        places.note(entity, place(&bounds, shown, &transform.into()));
        let rect = Rect::new(98.0, 54.0, 106.0, 58.0).inflate(UNIT_MARGIN);
        assert_eq!(places.of(entity), Some(rect));
        places.frame = 5;
        assert_eq!(places.of(entity), None);
    }
}
