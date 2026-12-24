//! Units drawn from 8-bit sheets, in the browser.
//!
//! The website's unit sheets are 8-bit pictures with a palette each, and
//! [`arrivals`] keeps them so. A sprite can't be drawn from one as it is:
//! what a pixel holds is a place in the palette. [`dress`] gives every sprite
//! whose picture is such a sheet a [`SheetMaterial`] in place of the engine's
//! own. It goes by the sprite's picture alone, so whatever draws a unit (its
//! body, its team colours, its silhouette, its fall) goes on being an
//! ordinary [`Sprite`] and needs to know nothing of this.
//!
//! Everyone on a sheet in the same tint shares one material, and the
//! instance's tag says which cell to draw and how solid. The engine makes a
//! material for every frame of every animation instead.
//!
//! Desktop has the sheets in full colour, and none of this.

mod arrivals;

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use bevy::app::MainScheduleOrder;
use bevy::asset::StrongHandle;
use bevy::core_pipeline::core_2d::Transparent2d;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::math::FloatOrd;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::render_phase::ViewSortedRenderPhases;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::shader::ShaderRef;
use bevy::sprite::Anchor;
use bevy::sprite_render::{
    AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin,
    RenderMesh2dInstances, SpriteMeshMaterial,
};

pub(super) use arrivals::{Picture, Sheets, Wanted};
use arrivals::{SheetFile, SheetFileLoader};

use super::decoding::{self, Pressure};
use super::sunlight::{self, PreserveColor, Sunlight};
use super::{ArtAssets, MatchArtLoading};
use crate::game_state::GameState;
use crate::overlays::{Silhouette, TeamLayer};

/// Whether this build has its unit sheets come through [`Sheets`].
pub(super) const fn packed() -> bool {
    cfg!(target_arch = "wasm32")
}

/// Runs [`dress`] once every system of `Update` has had its say on the
/// sprites, and before the engine gives new ones a material: no sprite is
/// ever drawn from an 8-bit sheet as if it were in full colour.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct DressSprites;

pub(super) struct SheetPlugin;

impl Plugin for SheetPlugin {
    fn build(&self, app: &mut App) {
        if packed() {
            draw_from_sheets(app);
        }
    }
}

fn draw_from_sheets(app: &mut App) {
    app.init_asset::<SheetFile>()
        .init_asset_loader::<SheetFileLoader>()
        .init_asset::<Dressed>()
        .add_plugins(Material2dPlugin::<SheetMaterial>::default())
        .add_systems(PreUpdate, bring_in)
        .init_schedule(DressSprites)
        .add_systems(DressSprites, dress);
    app.world_mut()
        .resource_mut::<MainScheduleOrder>()
        .insert_after(Update, DressSprites);
    if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
        render_app.add_systems(
            Render,
            keep_depth
                .after(RenderSystems::Queue)
                .before(RenderSystems::PhaseSort),
        );
    }
}

/// Bring in the sheets on their way, for as long as the frame allows.
fn bring_in(
    art: Option<ResMut<ArtAssets>>,
    server: Res<AssetServer>,
    mut files: ResMut<Assets<SheetFile>>,
    mut images: ResMut<Assets<Image>>,
    (state, loading): (Res<State<GameState>>, Res<MatchArtLoading>),
) {
    let Some(mut art) = art else { return };
    // Nothing that watches the art cares which sheets are here.
    let art = art.bypass_change_detection();
    let Some(sheets) = art.sheets_mut() else {
        return;
    };
    sheets.let_go();
    if sheets.all_here() {
        return;
    }
    let mut pressure = Pressure::of(&state, &loading);
    if pressure == Pressure::Play && sheets.seen_waits() {
        pressure = Pressure::Seen;
    }
    let mut most = decoding::allowance(pressure, decoding::work());
    if decoding::pictures_wait() {
        most *= 0.5;
    }
    let settled = sheets.arrivals();
    let began = Instant::now();
    let ms = || began.elapsed().as_secs_f32() * 1000.0;
    sheets.take_in(&mut files, |file| server.load_state(file).is_failed());
    sheets.decode(&mut images, || ms() >= most);
    decoding::spent(ms());
    sheets.fetch(|path| server.load(path.to_owned()));
    if sheets.arrivals() != settled {
        art.note_sheets_here();
    }
}

/// Tells the engine that a sprite has a material of the game's making, so
/// that it makes none itself (it does for a sprite with no
/// [`SpriteMaterial`]). Nothing is drawn with this one: its plugin is left
/// out.
#[derive(Asset, Reflect, AsBindGroup, Clone)]
pub(super) struct Dressed {}

impl MaterialExtension2d for Dressed {}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
struct Marking(bool);

impl From<&SheetMaterial> for Marking {
    fn from(sheet: &SheetMaterial) -> Self {
        Self(sheet.marking)
    }
}

/// An 8-bit sheet in one tint. The mesh tag of whatever wears it says which
/// cell it is drawn from and how solid it is ([`Look::tag`]).
#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Marking)]
struct SheetMaterial {
    /// Team colours and silhouettes keep their colour after dark.
    marking: bool,
    /// Linear RGB, and how many cells there are to a row.
    #[uniform(0)]
    tint: Vec4,
    /// The first cell in texels: left, top, width and height.
    #[uniform(0)]
    cell: Vec4,
    /// The sprite in world px: its size, and where its middle is from the
    /// ground point.
    #[uniform(0)]
    quad: Vec4,
    #[texture(1)]
    sheet: Handle<Image>,
    #[texture(2)]
    palette: Handle<Image>,
}

impl Material2d for SheetMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/sheet.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/sheet.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }

    fn specialize(
        _: &Material2dPipeline,
        desc: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        key: Material2dKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        if key.bind_group_data.0 {
            sunlight::preserve_color(desc);
        }
        Ok(())
    }
}

/// How a sprite is drawn from its sheet: what its material holds, which it
/// shares with everyone on the sheet in the same tint, and its own tag.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Look {
    tint: Vec4,
    cell: Vec4,
    quad: Vec4,
    /// Which cell, counted along the rows (the low 16 bits), and how solid
    /// (the high 16).
    tag: u32,
}

impl Look {
    /// What the engine works out for a sprite's own material
    /// (`SpriteMeshMaterial`), with the cell and the opacity apart. `cells`
    /// is its atlas, and `sheet` the size of its picture.
    fn of(
        sprite: &Sprite,
        anchor: &Anchor,
        cells: Option<&TextureAtlasLayout>,
        sheet: UVec2,
    ) -> Self {
        let index = sprite.texture_atlas.as_ref().map_or(0, |atlas| atlas.index);
        let cells = cells.map_or(&[][..], |layout| &layout.textures);
        let index = index.min(cells.len().saturating_sub(1));
        let (cell, columns, index) = match (cells, sprite.rect) {
            // All alike, in rows as wide as the sheet.
            ([first, ..], None) => {
                let first = first.as_rect();
                let columns = (sheet.x as f32 / first.width()).floor().max(1.0);
                (first, columns, index as u32)
            }
            // A part of a cell, or of the whole picture: a cell of its own
            // (a ship going under shows less and less of itself).
            (_, part) => {
                let whole = cells.get(index).map_or(
                    Rect::from_corners(Vec2::ZERO, sheet.as_vec2()),
                    URect::as_rect,
                );
                let cell = part.map_or(whole, |part| {
                    Rect::from_corners(whole.min + part.min, whole.min + part.max)
                });
                (cell, 1.0, 0)
            }
        };
        let size = sprite.custom_size.unwrap_or(cell.size());
        let middle = -size * anchor.0;
        let tint = sprite.color.to_linear();
        let solid = (tint.alpha.clamp(0.0, 1.0) * 65535.0).round() as u32;
        Self {
            tint: Vec4::new(tint.red, tint.green, tint.blue, columns),
            cell: Vec4::new(cell.min.x, cell.min.y, cell.width(), cell.height()),
            quad: Vec4::new(size.x, size.y, middle.x, middle.y),
            tag: (index & 0xffff) | (solid << 16),
        }
    }
}

/// What tells one [`SheetMaterial`] from another.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Cut {
    sheet: AssetId<Image>,
    marking: bool,
    numbers: [u32; 12],
}

impl Cut {
    fn of(sheet: AssetId<Image>, marking: bool, look: &Look) -> Self {
        let mut numbers = [0; 12];
        let all = [look.tint, look.cell, look.quad].map(|numbers| numbers.to_array());
        for (number, value) in numbers.iter_mut().zip(all.as_flattened()) {
            *number = value.to_bits();
        }
        Self {
            sheet,
            marking,
            numbers,
        }
    }
}

/// What [`dress`] knows from one frame to the next.
#[derive(Default)]
struct Wardrobe {
    /// The materials worn by anyone.
    materials: HashMap<Cut, Weak<StrongHandle>>,
    dressed: Option<Handle<Dressed>>,
    /// The sheets that had come, and whether the sun was on, when every
    /// sprite was last looked at.
    seen: Option<(u64, bool)>,
}

/// Give each sprite whose picture is an 8-bit sheet its [`SheetMaterial`],
/// and nothing to be drawn with while its sheet is on its way.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dress(
    mut commands: Commands,
    art: Option<Res<ArtAssets>>,
    sun: Res<Sunlight>,
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut markers: ResMut<Assets<Dressed>>,
    mut materials: ResMut<Assets<SheetMaterial>>,
    mut wardrobe: Local<Wardrobe>,
    mut sprites: Query<(
        Entity,
        Ref<Sprite>,
        Ref<Anchor>,
        Has<TeamLayer>,
        Has<Silhouette>,
        Has<SpriteMaterial<Dressed>>,
        Option<(&mut MeshMaterial2d<SheetMaterial>, &mut MeshTag)>,
    )>,
) {
    let Some(sheets) = art.as_ref().and_then(|art| art.sheets()) else {
        return;
    };
    let Wardrobe {
        materials: worn_materials,
        dressed,
        seen,
    } = &mut *wardrobe;
    let now = Some((sheets.arrivals(), sun.enabled));
    let all = std::mem::replace(seen, now) != now;
    worn_materials.retain(|_, material| material.strong_count() > 0);
    let dressed = dressed.get_or_insert_with(|| markers.add(Dressed {}));

    for (entity, sprite, anchor, team, silhouette, was_dressed, worn) in &mut sprites {
        if !(all || sprite.is_changed() || anchor.is_changed()) {
            continue;
        }
        let palette = match sheets.picture(sprite.image.id()) {
            // An ordinary picture: the engine sees to it.
            None | Some(Picture::FullColour) => {
                if was_dressed {
                    commands.entity(entity).try_remove::<(
                        SpriteMaterial<Dressed>,
                        MeshMaterial2d<SheetMaterial>,
                        MeshTag,
                    )>();
                }
                continue;
            }
            Some(Picture::Coming | Picture::Missing) => None,
            Some(Picture::Indexed(palette)) => Some(palette),
        };
        if !was_dressed {
            commands
                .entity(entity)
                .try_remove::<(
                    SpriteMaterial<PreserveColor>,
                    MeshMaterial2d<SpriteMeshMaterial>,
                )>()
                .try_insert(SpriteMaterial(dressed.clone()));
        }
        let picture = images.get(sprite.image.id());
        let Some((palette, picture)) = palette.zip(picture) else {
            if worn.is_some() {
                commands
                    .entity(entity)
                    .try_remove::<(MeshMaterial2d<SheetMaterial>, MeshTag)>();
            }
            continue;
        };
        let cells = sprite.texture_atlas.as_ref();
        let cells = cells.and_then(|atlas| layouts.get(&atlas.layout));
        let look = Look::of(&sprite, &anchor, cells, picture.size());
        let marking = sun.enabled && (team || silhouette);
        let cut = Cut::of(sprite.image.id(), marking, &look);
        let shared = worn_materials.get(&cut).and_then(Weak::upgrade);
        let material = shared.map(Handle::Strong).unwrap_or_else(|| {
            let material = materials.add(SheetMaterial {
                marking,
                tint: look.tint,
                cell: look.cell,
                quad: look.quad,
                sheet: sprite.image.clone(),
                palette: palette.clone(),
            });
            if let Handle::Strong(strong) = &material {
                worn_materials.insert(cut, Arc::downgrade(strong));
            }
            material
        });
        match worn {
            Some((mut wears, mut tag)) => {
                if wears.0 != material {
                    wears.0 = material;
                }
                if tag.value != look.tag {
                    tag.value = look.tag;
                }
            }
            None => {
                commands
                    .entity(entity)
                    .try_insert((MeshMaterial2d(material), MeshTag::new(look.tag)));
            }
        }
    }
}

/// Draw everything transparent at the depth it is at now. The engine notes
/// it when a sprite is given a material and not again: enough while every
/// new frame of an animation is a new material, but a unit walking on in
/// the same one would stay behind what it has passed.
fn keep_depth(
    mut phases: ResMut<ViewSortedRenderPhases<Transparent2d>>,
    instances: Res<RenderMesh2dInstances>,
) {
    for phase in phases.values_mut() {
        for item in phase.items.values_mut() {
            if let Some(instance) = instances.get(&item.entity.1) {
                let depth = instance.transforms.world_from_local.translation.z;
                item.sort_key = FloatOrd(depth);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four headings of four frames each, 40 by 50 pixels.
    fn grid() -> TextureAtlasLayout {
        TextureAtlasLayout::from_grid(UVec2::new(40, 50), 4, 4, None, None)
    }

    const SHEET: UVec2 = UVec2::new(160, 200);

    fn cell(index: usize) -> Sprite {
        Sprite {
            texture_atlas: Some(TextureAtlas {
                layout: Handle::default(),
                index,
            }),
            custom_size: Some(Vec2::new(20.0, 25.0)),
            ..default()
        }
    }

    /// Where the shader finds the corners of a sprite in its sheet, and in
    /// the world: `shaders/sheet.wesl`.
    fn corners(look: &Look) -> (Rect, Rect) {
        let index = look.tag & 0xffff;
        let columns = look.tint.w as u32;
        let place = UVec2::new(index % columns, index / columns).as_vec2();
        let size = look.cell.zw();
        let from = look.cell.xy() + place * size;
        let world = Rect::from_center_size(look.quad.zw(), look.quad.xy());
        (Rect::from_corners(from, from + size), world)
    }

    #[test]
    fn every_frame_of_a_clip_shares_a_material() {
        let grid = grid();
        let anchor = Anchor(Vec2::new(0.1, -0.3));
        let looks: Vec<Look> = (0..16)
            .map(|index| Look::of(&cell(index), &anchor, Some(&grid), SHEET))
            .collect();
        let sheet = AssetId::default();
        for (index, look) in looks.iter().enumerate() {
            assert!(Cut::of(sheet, false, look) == Cut::of(sheet, false, &looks[0]));
            let (from, to) = corners(look);
            assert_eq!(from, grid.textures[index].as_rect());
            // Held by a point right of its middle and near its foot.
            assert_eq!(to.size(), Vec2::new(20.0, 25.0));
            assert_eq!(to.center(), Vec2::new(-2.0, 7.5));
            assert_eq!(look.tag >> 16, 65535);
        }
        // Team colours by night are drawn another way.
        assert!(Cut::of(sheet, false, &looks[0]) != Cut::of(sheet, true, &looks[0]));
    }

    #[test]
    fn fading_leaves_the_material_alone_and_another_tint_does_not() {
        let grid = grid();
        let look = |color: Color| {
            let sprite = Sprite { color, ..cell(3) };
            Look::of(&sprite, &Anchor::CENTER, Some(&grid), SHEET)
        };
        let cut = |look: &Look| Cut::of(AssetId::default(), false, look);
        let solid = look(Color::WHITE);
        let half = look(Color::WHITE.with_alpha(0.5));
        assert!(cut(&solid) == cut(&half));
        assert_eq!((solid.tag >> 16, half.tag >> 16), (65535, 32768));
        assert_eq!(solid.tag & 0xffff, half.tag & 0xffff);
        // Brighter than white, as a player's colour may be.
        let bright = look(Color::LinearRgba(LinearRgba::new(1.3, 0.2, 0.0, 1.0)));
        assert!(cut(&solid) != cut(&bright));
        assert_eq!(bright.tint.xyz(), Vec3::new(1.3, 0.2, 0.0));
    }

    #[test]
    fn a_ship_going_under_shows_the_top_of_its_cell() {
        let grid = grid();
        // `casualties` cuts the cell out of the whole sheet.
        let whole = grid.textures[6].as_rect();
        let part = Rect::from_corners(whole.min, whole.min + Vec2::new(40.0, 12.5));
        let sinking = Sprite {
            rect: Some(part),
            custom_size: Some(Vec2::new(20.0, 6.25)),
            texture_atlas: None,
            ..default()
        };
        let look = Look::of(&sinking, &Anchor::CENTER, None, SHEET);
        assert_eq!(corners(&look).0, part);
        // A part of an atlas cell is measured from that cell.
        let sinking = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 40.0, 12.5)),
            ..cell(6)
        };
        let look = Look::of(&sinking, &Anchor::CENTER, Some(&grid), SHEET);
        assert_eq!(corners(&look).0, part);
    }

    /// A page with the engine's own sprites, and ours.
    struct Page {
        app: App,
        sheet: Handle<Image>,
    }

    impl Page {
        fn new() -> Self {
            let mut app = App::new();
            app.add_plugins((
                TaskPoolPlugin::default(),
                bevy::asset::AssetPlugin::default(),
                bevy::mesh::MeshPlugin,
                bevy::image::TextureAtlasPlugin,
            ))
            .init_asset::<Image>()
            .init_asset::<bevy::shader::Shader>()
            .add_plugins((
                bevy::sprite_render::SpriteMeshPlugin,
                SpriteMaterialPlugin::<PreserveColor>::default(),
            ))
            .insert_resource(State::new(GameState::InGame))
            .init_resource::<MatchArtLoading>()
            .init_resource::<Sunlight>()
            .add_systems(Startup, super::super::load_art_assets)
            .add_systems(Update, sunlight::protect_colors);
            draw_from_sheets(&mut app);
            app.update();
            let sheet = app
                .world_mut()
                .resource_scope(|world, mut art: Mut<ArtAssets>| {
                    art.as_on_a_page(world.resource::<Assets<Image>>());
                    art.sheets_mut().unwrap().ask("sheet.png")
                });
            Self { app, sheet }
        }

        fn arrive(&mut self) {
            let picture = Image::new_fill(
                bevy::render::render_resource::Extent3d {
                    width: SHEET.x,
                    height: SHEET.y,
                    depth_or_array_layers: 1,
                },
                bevy::render::render_resource::TextureDimension::D2,
                &[0],
                bevy::render::render_resource::TextureFormat::R8Unorm,
                bevy::asset::RenderAssetUsages::all(),
            );
            let world = self.app.world_mut();
            let mut images = world.resource_mut::<Assets<Image>>();
            images.insert(self.sheet.id(), picture).unwrap();
            let mut art = world.resource_mut::<ArtAssets>();
            art.sheets_mut().unwrap().arrive(self.sheet.id());
        }

        fn unit(&mut self, index: usize) -> Entity {
            let layout = self.app.world().resource::<AssetServer>().add(grid());
            let mut sprite = cell(index);
            sprite.image = self.sheet.clone();
            sprite.texture_atlas.as_mut().unwrap().layout = layout;
            self.app.world_mut().spawn(sprite).id()
        }

        /// Its sheet material and tag, and whether the engine made it one.
        fn wears(&self, entity: Entity) -> (Option<(AssetId<SheetMaterial>, u32)>, bool) {
            let entity = self.app.world().entity(entity);
            let ours = entity.get::<MeshMaterial2d<SheetMaterial>>();
            let tag = entity.get::<MeshTag>();
            assert_eq!(ours.is_some(), tag.is_some());
            (
                ours.zip(tag)
                    .map(|(material, tag)| (material.0.id(), tag.value)),
                entity.contains::<MeshMaterial2d<SpriteMeshMaterial>>(),
            )
        }

        fn picture(&self, sheet: &Handle<Image>) -> Picture {
            let art = self.app.world().resource::<ArtAssets>();
            art.sheets().unwrap().picture(sheet.id()).unwrap().clone()
        }

        fn marking(&self, material: AssetId<SheetMaterial>) -> bool {
            let materials = self.app.world().resource::<Assets<SheetMaterial>>();
            materials.get(material).unwrap().marking
        }
    }

    #[test]
    fn a_unit_is_drawn_from_its_sheet_and_from_nothing_before_it_comes() {
        let mut page = Page::new();
        let house = page.app.world_mut().spawn(Sprite::default()).id();
        let (one, two) = (page.unit(3), page.unit(9));
        page.app.update();
        assert_eq!(page.wears(house), (None, true));
        assert_eq!(page.wears(one), (None, false));

        page.arrive();
        page.app.update();
        assert_eq!(page.wears(house), (None, true));
        let ((first, tag), (second, other)) =
            (page.wears(one).0.unwrap(), page.wears(two).0.unwrap());
        assert!(first == second && !page.wears(one).1);
        assert_eq!((tag, other), (3 | 65535 << 16, 9 | 65535 << 16));

        // The next frame of its walk is the same material.
        let mut sprite = page.app.world_mut().get_mut::<Sprite>(one).unwrap();
        sprite.texture_atlas.as_mut().unwrap().index = 4;
        page.app.update();
        assert_eq!(page.wears(one).0, Some((first, 4 | 65535 << 16)));
        // Once nobody wears it, it goes.
        for unit in [one, two] {
            page.app.world_mut().entity_mut(unit).despawn();
        }
        page.app.update();
        page.app.update();
        let materials = page.app.world().resource::<Assets<SheetMaterial>>();
        assert!(materials.is_empty());
    }

    #[test]
    fn team_colours_keep_theirs_after_dark_and_follow_the_switch() {
        let mut page = Page::new();
        let (body, team) = (page.unit(0), page.unit(0));
        let tint = Color::srgb(0.9, 0.1, 0.1);
        page.app
            .world_mut()
            .entity_mut(team)
            .insert(TeamLayer { tint });
        page.arrive();
        for enabled in [false, true, false, true] {
            page.app.world_mut().resource_mut::<Sunlight>().enabled = enabled;
            page.app.update();
            let (worn, engines) = page.wears(team);
            assert!(!engines && page.marking(worn.unwrap().0) == enabled);
            assert!(!page.marking(page.wears(body).0.unwrap().0));
            let entity = page.app.world().entity(team);
            assert!(!entity.contains::<SpriteMaterial<PreserveColor>>());
        }
    }

    #[test]
    fn a_unit_that_turns_to_a_full_picture_is_an_ordinary_sprite_again() {
        let mut page = Page::new();
        let unit = page.unit(0);
        page.arrive();
        page.app.update();
        assert!(page.wears(unit).0.is_some());
        page.app.world_mut().get_mut::<Sprite>(unit).unwrap().image = Handle::default();
        page.app.update();
        assert_eq!(page.wears(unit), (None, true));
        let sheet = page.sheet.clone();
        page.app.world_mut().get_mut::<Sprite>(unit).unwrap().image = sheet;
        page.app.update();
        assert!(page.wears(unit).0.is_some() && !page.wears(unit).1);
    }

    #[test]
    fn a_page_brings_a_sheet_in_from_its_file() {
        let mut page = Page::new();
        let path = "sprites/units/catapult_industrial_idle_base.png";
        let mut art = page.app.world_mut().resource_mut::<ArtAssets>();
        let sheet = art.sheets_mut().unwrap().ask(path);
        // The one in the repository is in full colour: an ordinary picture.
        let begun = Instant::now();
        while page.picture(&sheet) == Picture::Coming && begun.elapsed().as_secs() < 30 {
            page.app.update();
            std::thread::yield_now();
        }
        assert_eq!(page.picture(&sheet), Picture::FullColour);
        let images = page.app.world().resource::<Assets<Image>>();
        let size = images.get(&sheet).unwrap().size();
        assert!(size.x > 256 && size.x <= 2048, "{size}");
        // One that isn't there is given up, and holds nothing up.
        let page = page.app.world().resource::<ArtAssets>();
        assert!(page.sheets().unwrap().all_here());
    }
}
