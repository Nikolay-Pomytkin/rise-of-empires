//! Units drawn from 8-bit sheets.
//!
//! The unit sheets that players get are 8-bit pictures with a palette each,
//! and [`arrivals`] keeps them so. A sprite can't be drawn from one as it is:
//! what a pixel holds is a place in the palette. [`dress`] gives every sprite
//! whose picture is such a sheet a [`SheetMaterial`] in place of the engine's
//! own. It goes by the sprite's picture alone, so whatever draws a unit (its
//! body, its team colours, its silhouette, its fall) goes on being an
//! ordinary [`Sprite`] and needs to know nothing of this.
//!
//! All units share two such materials, so that they are drawn together
//! however many kinds there are: one for bodies, and one for what keeps its
//! colour after dark. What each unit in view is drawn from is copied into the
//! [`album`], and its tag says where that is ([`deal`]). The engine makes a
//! material for every frame of every animation instead.
//!
//! A build in a checkout has the original sheets, in full colour. They come
//! the same way, and the engine draws them as it does any other picture.

mod album;
mod arrivals;
mod ink;

use std::any::TypeId;

use bevy::app::MainScheduleOrder;
use bevy::asset::AssetMut;
use bevy::camera::visibility::{VisibilitySystems, VisibleEntities};
use bevy::ecs::change_detection::Tick;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::mesh::{MeshTag, MeshVertexBufferLayoutRef};
use bevy::platform::time::Instant;
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use bevy::sprite::Anchor;
use bevy::sprite_render::{
    AlphaMode2d, Material2d, Material2dKey, Material2dPipeline, Material2dPlugin,
    SpriteMeshMaterial,
};

use album::{Album, Given, Look, Sheet};
pub(super) use arrivals::{Picture, Sheets, Wanted};
use arrivals::{SheetFile, SheetFileLoader};

use super::decoding::{self, Pressure};
use super::sunlight::{self, PreserveColor, Sunlight};
use super::{ArtAssets, MatchArtLoading};
use crate::game_state::GameState;
use crate::overlays::{Silhouette, TeamLayer};

/// Runs [`dress`] once every system of `Update` has had its say on the
/// sprites, and before the engine gives new ones a material: no sprite is
/// ever drawn from an 8-bit sheet as if it were in full colour.
#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct DressSprites;

pub(super) struct SheetPlugin;

impl Plugin for SheetPlugin {
    fn build(&self, app: &mut App) {
        app.init_asset::<SheetFile>()
            .init_asset_loader::<SheetFileLoader>()
            .init_asset::<Dressed>()
            .add_plugins((Material2dPlugin::<SheetMaterial>::default(), album::plugin))
            .init_resource::<Dress>()
            .add_systems(PreUpdate, bring_in)
            .init_schedule(DressSprites)
            .add_systems(DressSprites, dress)
            .add_systems(PostUpdate, deal.after(VisibilitySystems::CheckVisibility));
        app.world_mut()
            .resource_mut::<MainScheduleOrder>()
            .insert_after(Update, DressSprites);
    }
}

/// Bring in the sheets on their way: in the browser, where they have yet to
/// be decoded, for as long as the frame allows.
fn bring_in(
    art: Option<ResMut<ArtAssets>>,
    server: Res<AssetServer>,
    mut files: ResMut<Assets<SheetFile>>,
    mut images: ResMut<Assets<Image>>,
    mut album: ResMut<Album>,
    (state, loading): (Res<State<GameState>>, Res<MatchArtLoading>),
) {
    let Some(mut art) = art else { return };
    // Nothing that watches the art cares which sheets are here.
    let art = art.bypass_change_detection();
    let sheets = art.sheets_mut();
    sheets.let_go();
    if !files.is_empty() && sheets.renew(&mut files, &mut images) {
        // What was copied from them is of the old ones.
        album.empty();
    }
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
    sheets.take_in(&mut files, &mut images, |file| {
        server.load_state(file).is_failed()
    });
    sheets.decode(&mut images, || ms() >= most);
    decoding::spent(ms());
    sheets.fetch(loading.opening(), |path| server.load(path.to_owned()));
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

/// The [`album`]. The mesh tag of whatever wears it says at which place of it
/// that is, and how solid ([`album::tag`]).
#[derive(Asset, TypePath, AsBindGroup, Clone)]
#[bind_group_data(Marking)]
struct SheetMaterial {
    /// Team colours and silhouettes keep their colour after dark.
    marking: bool,
    #[texture(0, dimension = "2d_array")]
    cells: Handle<Image>,
    #[texture(1)]
    palettes: Handle<Image>,
    #[texture(2, sample_type = "u_int")]
    looks: Handle<Image>,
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

/// What everything drawn from the album wears.
#[derive(Resource)]
pub(super) struct Dress {
    engine: Handle<Dressed>,
    body: Handle<SheetMaterial>,
    marking: Handle<SheetMaterial>,
}

impl FromWorld for Dress {
    fn from_world(world: &mut World) -> Self {
        let engine = world.resource_mut::<Assets<Dressed>>().add(Dressed {});
        let album = world.resource::<Album>();
        let [body, marking] = [false, true].map(|marking| SheetMaterial {
            marking,
            cells: album.cells.clone(),
            palettes: album.palettes.clone(),
            looks: album.looks.clone(),
        });
        let mut materials = world.resource_mut::<Assets<SheetMaterial>>();
        Self {
            engine,
            body: materials.add(body),
            marking: materials.add(marking),
        }
    }
}

/// The shadow where a unit on foot touches the ground: a [`Sprite`], as its
/// body is, and drawn in one go with it.
#[derive(Component)]
pub(super) struct FootShadow;

impl FootShadow {
    /// In world px.
    pub(super) const SIZE: Vec2 = Vec2::new(84.0, 40.0);

    /// What one is made of.
    pub(super) fn bundle(dress: &Dress) -> impl Bundle {
        (
            Self,
            Sprite::from_color(Color::WHITE, Self::SIZE),
            SpriteMaterial(dress.engine.clone()),
            MeshMaterial2d(dress.body.clone()),
            MeshTag::new(album::shadow_tag()),
        )
    }
}

/// What a sprite looked like when it was given its place in the album, and
/// which look the place was given to. Only as long as nothing of it has
/// changed is it still drawn there.
#[derive(Component, Default)]
pub(super) struct Dealt {
    sprite: Tick,
    anchor: Tick,
    edition: u32,
    shown: Rect,
}

impl Dealt {
    /// Where from the ground point it is drawn, in world px: the part of its
    /// sprite that isn't empty.
    pub(super) fn shown(&self) -> Option<Rect> {
        (self.edition != 0).then_some(self.shown)
    }
}

/// Give each sprite whose picture is an 8-bit sheet its [`SheetMaterial`],
/// and nothing to be drawn with while its sheet is on its way.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn dress(
    mut commands: Commands,
    art: Option<Res<ArtAssets>>,
    sun: Res<Sunlight>,
    dress: Res<Dress>,
    mut album: ResMut<Album>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SheetMaterial>>,
    // The sheets that had come, and whether the sun was on, when every
    // sprite was last looked at.
    mut seen: Local<Option<(u64, bool)>>,
    mut sprites: Query<
        (
            Entity,
            Ref<Sprite>,
            Has<TeamLayer>,
            Has<Silhouette>,
            Has<SpriteMaterial<Dressed>>,
            Option<&mut MeshMaterial2d<SheetMaterial>>,
        ),
        Without<FootShadow>,
    >,
) {
    // A larger album is another texture, to be bound anew.
    if album.grow(&mut images) {
        for material in [&dress.body, &dress.marking] {
            materials.get_mut(material).map(AssetMut::into_inner);
        }
    }
    let Some(sheets) = art.as_ref().map(|art| art.sheets()) else {
        return;
    };
    let now = Some((sheets.arrivals(), sun.enabled));
    let all = std::mem::replace(&mut *seen, now) != now;
    for (entity, sprite, team, silhouette, was_dressed, worn) in &mut sprites {
        if !(all || sprite.is_changed()) {
            continue;
        }
        let here = match sheets.picture(sprite.image.id()) {
            // An ordinary picture: the engine sees to it.
            None | Some(Picture::FullColour) => {
                if was_dressed {
                    commands.entity(entity).try_remove::<(
                        SpriteMaterial<Dressed>,
                        MeshMaterial2d<SheetMaterial>,
                        MeshTag,
                        Dealt,
                    )>();
                }
                continue;
            }
            Some(Picture::Coming | Picture::Missing) => false,
            Some(Picture::Indexed(_)) => true,
        };
        if !was_dressed {
            commands
                .entity(entity)
                .try_remove::<(
                    SpriteMaterial<PreserveColor>,
                    MeshMaterial2d<SpriteMeshMaterial>,
                )>()
                .try_insert(SpriteMaterial(dress.engine.clone()));
        }
        let material = if sun.enabled && (team || silhouette) {
            &dress.marking
        } else {
            &dress.body
        };
        match worn {
            Some(_) if !here => {
                commands
                    .entity(entity)
                    .try_remove::<(MeshMaterial2d<SheetMaterial>, MeshTag, Dealt)>();
            }
            None if here => {
                commands.entity(entity).try_insert((
                    MeshMaterial2d(material.clone()),
                    MeshTag::default(),
                    Dealt::default(),
                ));
            }
            Some(mut wears) if wears.0 != *material => wears.0 = material.clone(),
            _ => {}
        }
    }
}

/// Give everyone in view who is drawn from a sheet their place in the album.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn deal(
    art: Option<Res<ArtAssets>>,
    sun: Res<Sunlight>,
    images: Res<Assets<Image>>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    mut album: ResMut<Album>,
    cameras: Query<&VisibleEntities, With<Camera2d>>,
    mut worn: Query<(Ref<Sprite>, Ref<Anchor>, &mut MeshTag, &mut Dealt)>,
    mut new: Local<Vec<(Entity, Look)>>,
) {
    let Some(sheets) = art.as_ref().map(|art| art.sheets()) else {
        return;
    };
    album.turn();
    let (hour, on) = sun.drawn();
    album.light(hour, on);
    // First whoever has a place, or whose look has. What nobody has asked for
    // by then may go to make room.
    let place_of = |tag: &MeshTag| (tag.value & 0xffff) as u16;
    for entity in cameras.iter().flat_map(|it| it.get(TypeId::of::<Mesh2d>())) {
        let Ok((sprite, anchor, mut tag, mut dealt)) = worn.get_mut(*entity) else {
            continue;
        };
        let ticks = (sprite.last_changed(), anchor.last_changed());
        if ticks == (dealt.sprite, dealt.anchor) && album.keep(place_of(&tag), dealt.edition) {
            continue;
        }
        let cells = sprite.texture_atlas.as_ref();
        let cells = cells.and_then(|atlas| layouts.get(&atlas.layout));
        let size = images.get(&sprite.image).map_or(UVec2::ONE, Image::size);
        let look = Look::of(&sprite, &anchor, cells, size);
        (dealt.sprite, dealt.anchor) = ticks;
        let given = album.find(&look);
        if given.is_none() {
            new.push((*entity, look));
        }
        give(given, &sprite, &mut tag, &mut dealt);
    }
    for (entity, look) in new.drain(..) {
        let Ok((sprite, _, mut tag, mut dealt)) = worn.get_mut(entity) else {
            continue;
        };
        let given = album.find(&look).or_else(|| {
            let Some(Picture::Indexed(key)) = sheets.picture(sprite.image.id()) else {
                return None;
            };
            let size = images.get(&sprite.image)?.size();
            album.add(&look, &Sheet { size, key })
        });
        give(given, &sprite, &mut tag, &mut dealt);
    }
}

/// Have a sprite drawn at the place it is `given`, or not at all.
fn give(given: Option<Given>, sprite: &Sprite, tag: &mut MeshTag, dealt: &mut Dealt) {
    let (place, edition, shown) = given.map_or((0, 0, Rect::EMPTY), |given| {
        (given.place, given.edition, given.shown)
    });
    tag.value = album::tag(place, sprite.color.alpha());
    dealt.edition = edition;
    dealt.shown = shown;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four headings of four frames each, 40 by 50 pixels.
    fn grid() -> TextureAtlasLayout {
        TextureAtlasLayout::from_grid(UVec2::new(40, 50), 4, 4, None, None)
    }

    const SHEET: UVec2 = UVec2::new(160, 200);

    /// The game with the engine's own sprites, and ours.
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
                SheetPlugin,
            ))
            .insert_resource(State::new(GameState::InGame))
            .init_resource::<MatchArtLoading>()
            .init_resource::<Sunlight>()
            .add_systems(Startup, super::super::load_art_assets)
            .add_systems(Update, sunlight::protect_colors);
            app.world_mut().spawn(Camera2d);
            app.update();
            let mut art = app.world_mut().resource_mut::<ArtAssets>();
            let sheet = art.sheets_mut().ask("sheet.png");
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
            art.sheets_mut().arrive(self.sheet.id());
        }

        /// In view.
        fn unit(&mut self, index: usize) -> Entity {
            let layout = self.app.world().resource::<AssetServer>().add(grid());
            let sprite = Sprite {
                image: self.sheet.clone(),
                texture_atlas: Some(TextureAtlas { layout, index }),
                custom_size: Some(Vec2::new(20.0, 25.0)),
                ..default()
            };
            let unit = self.app.world_mut().spawn(sprite).id();
            self.show(unit, true);
            unit
        }

        /// Have the camera see `entity`, or lose sight of it.
        fn show(&mut self, entity: Entity, seen: bool) {
            let world = self.app.world_mut();
            let mut cameras = world.query_filtered::<&mut VisibleEntities, With<Camera2d>>();
            let mut visible = cameras.single_mut(world).unwrap();
            let visible = visible.get_mut(TypeId::of::<Mesh2d>());
            visible.retain(|it| *it != entity);
            if seen {
                visible.push(entity);
            }
        }

        /// Turn a unit to another frame.
        fn turn(&mut self, unit: Entity, index: usize) {
            let mut sprite = self.app.world_mut().get_mut::<Sprite>(unit).unwrap();
            sprite.texture_atlas.as_mut().unwrap().index = index;
        }

        /// Its sheet material, and whether the engine made it one.
        fn wears(&self, entity: Entity) -> (Option<AssetId<SheetMaterial>>, bool) {
            let entity = self.app.world().entity(entity);
            let ours = entity.get::<MeshMaterial2d<SheetMaterial>>();
            assert_eq!(ours.is_some(), entity.contains::<MeshTag>());
            assert_eq!(ours.is_some(), entity.contains::<Dealt>());
            (
                ours.map(|material| material.0.id()),
                entity.contains::<MeshMaterial2d<SpriteMeshMaterial>>(),
            )
        }

        /// The cell of the sheet it is drawn from, and how solid it is.
        fn drawn(&self, entity: Entity) -> Option<(usize, u32)> {
            let tag = self.app.world().entity(entity).get::<MeshTag>()?.value;
            let album = self.app.world().resource::<Album>();
            let (sheet, cell) = album.drawn_from(tag)?;
            assert_eq!(sheet, self.sheet.id());
            let cells = grid().textures;
            let cell = cells.iter().position(|it| it.as_rect() == cell);
            Some((cell.unwrap(), tag >> 16))
        }

        fn picture(&self, sheet: &Handle<Image>) -> Picture {
            let art = self.app.world().resource::<ArtAssets>();
            art.sheets().picture(sheet.id()).unwrap().clone()
        }

        fn marking(&self, material: AssetId<SheetMaterial>) -> bool {
            let materials = self.app.world().resource::<Assets<SheetMaterial>>();
            materials.get(material).unwrap().marking
        }
    }

    const SOLID: u32 = 65535;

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
        let worn = page.wears(one);
        assert!(worn.0.is_some() && !worn.1);
        assert_eq!(page.wears(two), worn);
        assert_eq!(page.drawn(one), Some((3, SOLID)));
        assert_eq!(page.drawn(two), Some((9, SOLID)));

        // The next frame of its walk, and it fades.
        page.turn(one, 4);
        page.app.update();
        assert_eq!(page.drawn(one), Some((4, SOLID)));
        let mut sprite = page.app.world_mut().get_mut::<Sprite>(one).unwrap();
        sprite.color.set_alpha(0.5);
        page.app.update();
        assert_eq!(page.drawn(one), Some((4, 32768)));
        assert_eq!(page.wears(one), worn);
    }

    #[test]
    fn only_what_is_in_view_has_a_place_and_it_is_right_when_it_comes_back() {
        let mut page = Page::new();
        let (one, two) = (page.unit(3), page.unit(9));
        page.show(two, false);
        page.arrive();
        page.app.update();
        assert_eq!(page.drawn(one), Some((3, SOLID)));
        assert_eq!(page.drawn(two), None);
        // It turns while nobody sees it, and on the way in.
        page.show(one, false);
        page.turn(one, 5);
        page.app.update();
        page.show(one, true);
        page.show(two, true);
        page.turn(two, 10);
        page.app.update();
        assert_eq!(page.drawn(one), Some((5, SOLID)));
        assert_eq!(page.drawn(two), Some((10, SOLID)));
        // It is where its anchor says.
        let shown = |page: &Page| page.app.world().get::<Dealt>(one).unwrap().shown();
        assert_eq!(shown(&page), Some(Rect::new(-10.0, -12.5, 10.0, 12.5)));
        *page.app.world_mut().get_mut::<Anchor>(one).unwrap() = Anchor::BOTTOM_LEFT;
        page.app.update();
        assert_eq!(shown(&page), Some(Rect::new(0.0, 0.0, 20.0, 25.0)));
        // Its place may have gone to somebody else meanwhile.
        page.show(one, false);
        page.app.world_mut().resource_mut::<Album>().empty();
        page.app.update();
        page.show(one, true);
        page.app.update();
        assert_eq!(page.drawn(one), Some((5, SOLID)));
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
            assert!(!engines && page.marking(worn.unwrap()) == enabled);
            assert!(!page.marking(page.wears(body).0.unwrap()));
            assert_eq!(page.drawn(team), Some((0, SOLID)));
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
        assert_eq!(page.drawn(unit), Some((0, SOLID)));
    }

    #[test]
    fn a_larger_album_is_bound_anew() {
        let mut page = Page::new();
        let unit = page.unit(3);
        page.arrive();
        page.app.update();
        let bound = |page: &mut Page| {
            page.app.update();
            let world = page.app.world_mut();
            let mut events = world.resource_mut::<Messages<AssetEvent<SheetMaterial>>>();
            let changed = |event: &AssetEvent<_>| matches!(event, AssetEvent::Modified { .. });
            events.drain().filter(changed).count()
        };
        bound(&mut page);
        assert_eq!(bound(&mut page), 0);
        page.app.world_mut().resource_mut::<Album>().crowd();
        assert_eq!(bound(&mut page), 2);
        assert_eq!(bound(&mut page), 0);
        assert_eq!(page.drawn(unit), Some((3, SOLID)));
    }

    #[test]
    fn a_shadow_at_a_units_feet_is_drawn_with_the_bodies() {
        let mut page = Page::new();
        let unit = page.unit(0);
        let shadow = FootShadow::bundle(page.app.world().resource::<Dress>());
        let shadow = page.app.world_mut().spawn(shadow).id();
        page.show(shadow, true);
        page.arrive();
        page.app.update();
        page.app.update();
        let entity = page.app.world().entity(shadow);
        let material = entity.get::<MeshMaterial2d<SheetMaterial>>().unwrap();
        assert_eq!(Some(material.0.id()), page.wears(unit).0);
        assert!(!entity.contains::<MeshMaterial2d<SpriteMeshMaterial>>());
        assert_eq!(entity.get::<MeshTag>().unwrap().value, album::shadow_tag());
        // The engine gives both the same mesh.
        let mesh = |entity: Entity| page.app.world().get::<Mesh2d>(entity).unwrap().0.id();
        assert_eq!(mesh(shadow), mesh(unit));
    }

    #[test]
    fn a_page_brings_a_sheet_in_from_its_file() {
        let mut page = Page::new();
        let path = "sprites/units/catapult_industrial_idle_base.png";
        let mut art = page.app.world_mut().resource_mut::<ArtAssets>();
        let sheet = art.sheets_mut().ask(path);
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
        assert!(page.sheets().all_here());
    }
}
