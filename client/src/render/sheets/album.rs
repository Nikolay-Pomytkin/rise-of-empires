//! What the units in view are drawn from, together in one texture.
//!
//! The engine draws neighbours in one go only if they are bound to the same
//! things, and the units of a battle come from dozens of sheets: hardly two
//! of them were drawn together. So the cell each is drawn from is copied out
//! of its sheet into the album, a texture of several layers, on the graphics
//! chip. The sheets' palettes come together in a second texture, and a third
//! says how each cell is drawn: from which part of which layer, how large and
//! in what tint. A unit's tag is a place in that third one, so all units can
//! share one material ([`super::SheetMaterial`]).
//!
//! A cell stays until its room is needed for another, and the ones nobody has
//! been drawn from for longest go first. An army on the march needs each of
//! its cells copied once.

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::core_pipeline::{Core2d, Core2dSystems};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::erased_render_asset::prepare_erased_assets;
use bevy::render::render_asset::{prepare_assets, RenderAssets};
use bevy::render::render_resource::{
    Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureDimension,
    TextureFormat,
};
use bevy::render::renderer::{RenderContext, RenderQueue};
use bevy::render::texture::GpuImage;
use bevy::render::{ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems};
use bevy::sprite::Anchor;

use super::arrivals::Key;
use super::SheetMaterial;

/// The side of a layer in texels. No sheet is larger.
const SIDE: u32 = 2048;
/// Room is given out in squares of this many texels a side: a layer is as
/// many squares across as a `u64` has bits.
const SQUARE: u32 = SIDE / u64::BITS;
const SQUARES: usize = u64::BITS as usize;

/// How many layers there are to begin with, of 4 MB each, and at most. Every
/// device that runs the game takes 256.
const LAYERS: u32 = 4;
const MOST_LAYERS: u32 = 16;

/// How many looks there is room for. The texture that describes them has
/// [`LOOKS_IN_ROW`] in a row, of [`TEXELS`] texels each.
const LOOKS: usize = 4096;
const LOOKS_IN_ROW: usize = 64;
const TEXELS: usize = 4;

/// How many palettes there is room for, a row of 256 colours each. A match
/// loads some hundreds of sheets.
const PALETTES: u32 = 1024;

/// The first two places are taken. Nothing is drawn at the first, and at this
/// one the shadow where a unit touches the ground: no picture at all.
const SHADOW: u16 = 1;

/// The album gets more layers rather than let go of what somebody was drawn
/// from this many frames ago.
const RECENT: u32 = 300;

/// How a sprite is drawn from its sheet, but for how solid it is: everyone
/// of the same look shares a place in the album.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Look {
    sheet: AssetId<Image>,
    /// The bits of the numbers that the shader is given: linear RGB.
    tint: [u32; 3],
    /// The sprite in world px: its size, and where its middle is from the
    /// ground point.
    quad: [u32; 4],
    /// The cell in texels of the sheet: left, top, width and height.
    cell: [u32; 4],
}

impl Look {
    /// What the engine works out for a sprite's own material
    /// (`SpriteMeshMaterial`). `cells` is its atlas, and `size` that of its
    /// sheet.
    pub(super) fn of(
        sprite: &Sprite,
        anchor: &Anchor,
        cells: Option<&TextureAtlasLayout>,
        size: UVec2,
    ) -> Self {
        let index = sprite.texture_atlas.as_ref().map_or(0, |atlas| atlas.index);
        let cells = cells.map_or(&[][..], |layout| &layout.textures);
        let index = index.min(cells.len().saturating_sub(1));
        let whole = cells.get(index).map_or(
            Rect::from_corners(Vec2::ZERO, size.as_vec2()),
            URect::as_rect,
        );
        // A ship going under shows less and less of itself.
        let cell = sprite.rect.map_or(whole, |part| {
            Rect::from_corners(whole.min + part.min, whole.min + part.max)
        });
        let drawn = sprite.custom_size.unwrap_or(cell.size());
        let middle = -drawn * anchor.0;
        let tint = sprite.color.to_linear();
        let bits = |numbers: Vec4| numbers.to_array().map(f32::to_bits);
        Self {
            sheet: sprite.image.id(),
            tint: [tint.red, tint.green, tint.blue].map(f32::to_bits),
            quad: bits(Vec4::new(drawn.x, drawn.y, middle.x, middle.y)),
            cell: bits(Vec4::new(
                cell.min.x,
                cell.min.y,
                cell.width(),
                cell.height(),
            )),
        }
    }

    /// The texels it may be drawn from, the last ones included. Smoothing
    /// reaches a texel beyond the cell. Of what is empty only the innermost
    /// texels count.
    fn texels(&self, sheet: &Sheet) -> (UVec2, UVec2) {
        let [x, y, width, height] = self.cell.map(f32::from_bits);
        let first = Vec2::new(x, y).floor() - 1.0;
        let last = Vec2::new(x + width, y + height).ceil();
        let edge = sheet.size.saturating_sub(UVec2::ONE);
        let first = first.max(Vec2::ZERO).as_uvec2().min(edge);
        let last = last.max(Vec2::ZERO).as_uvec2().min(edge).max(first);
        sheet.key.ink.within(first, last)
    }

    /// Where from the ground point anything of it is drawn, in world px, if
    /// that is from the texels from `first` to `last`.
    fn shown(&self, first: UVec2, last: UVec2) -> Rect {
        let [x, y, width, height] = self.cell.map(f32::from_bits);
        let [across, down, right, up] = self.quad.map(f32::from_bits);
        // How far along the cell, from its left and top.
        let along = |texel: UVec2| {
            let along = (texel.as_vec2() - Vec2::new(x, y)) / Vec2::new(width, height);
            along.clamp(Vec2::ZERO, Vec2::ONE) - 0.5
        };
        let (from, to) = (along(first), along(last + 1));
        let size = Vec2::new(across, -down);
        let middle = Vec2::new(right, up);
        Rect::from_corners(middle + from * size, middle + to * size)
    }
}

/// The tag of what is drawn at a place of the album. Fading changes nothing
/// else.
pub(super) fn tag(place: u16, opacity: f32) -> u32 {
    let solid = (opacity.clamp(0.0, 1.0) * 65535.0).round() as u32;
    u32::from(place) | (solid << 16)
}

/// The tag of the shadow where a unit touches the ground.
pub(super) fn shadow_tag() -> u32 {
    tag(SHADOW, 1.0)
}

/// Which squares of each layer are taken: a bit each, a number for a row.
struct Room {
    layers: Vec<[u64; SQUARES]>,
    /// The row where there was room last. The next is looked for from there
    /// on.
    last: usize,
}

impl Room {
    /// Take a block of `size` squares: its first square, and its layer.
    fn take(&mut self, size: UVec2) -> Option<UVec3> {
        let [across, down] = size.to_array();
        if across > u64::BITS || down as usize > SQUARES {
            return None;
        }
        let rows = self.layers.len() * SQUARES;
        for row in (self.last..rows).chain(0..self.last) {
            let (layer, top) = (row / SQUARES, row % SQUARES);
            let Some(block) = self.layers[layer].get_mut(top..top + down as usize) else {
                continue;
            };
            let mut free = !block.iter().fold(0, |all, taken| all | taken);
            // What is left are the squares with enough free ones after them.
            for _ in 1..across {
                free &= free >> 1;
            }
            if free != 0 {
                let left = free.trailing_zeros();
                for taken in block {
                    *taken |= squares(left, across);
                }
                self.last = row;
                return Some(UVec3::new(left, top as u32, layer as u32));
            }
        }
        None
    }

    fn give_back(&mut self, at: UVec3, size: UVec2) {
        let rows = at.y as usize..(at.y + size.y) as usize;
        for taken in &mut self.layers[at.z as usize][rows] {
            *taken &= !squares(at.x, size.x);
        }
    }
}

/// The bits of `across` squares from `left` on.
fn squares(left: u32, across: u32) -> u64 {
    (u64::MAX >> (u64::BITS - across)) << left
}

/// One place of the album.
#[derive(Clone, Copy)]
struct Place {
    /// Whose it is. A number is never given out twice, so one who was away
    /// can tell whether the place is still theirs. Nought: nobody's.
    edition: u32,
    look: Option<Look>,
    at: UVec3,
    size: UVec2,
    /// Where from the ground point anything is drawn, in world px.
    shown: Rect,
    /// The frame in which it was last drawn from.
    needed: u32,
}

impl Place {
    const FREE: Self = Self {
        edition: 0,
        look: None,
        at: UVec3::ZERO,
        size: UVec2::ZERO,
        shown: Rect::EMPTY,
        needed: 0,
    };
}

/// What a sheet is, for a cell to be copied from it.
pub(super) struct Sheet<'a> {
    pub size: UVec2,
    pub key: &'a Arc<Key>,
}

/// What somebody is given: a place, which edition of it, and where from the
/// ground point anything is drawn there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Given {
    pub place: u16,
    pub edition: u32,
    pub shown: Rect,
}

/// Which looks have a place in the album, and what of it the graphics chip
/// has yet to be told.
#[derive(Resource)]
pub(super) struct Album {
    pub cells: Handle<Image>,
    pub palettes: Handle<Image>,
    pub looks: Handle<Image>,
    room: Room,
    places: Vec<Place>,
    /// The places nobody has.
    free: BTreeSet<u16>,
    held: HashMap<Look, u16>,
    /// The sheets that have a palette in the album, by its row.
    rows: HashMap<AssetId<Image>, u16>,
    /// What the shader reads about each look.
    table: Vec<[u32; TEXELS * 4]>,
    frame: u32,
    editions: u32,
    crowded: bool,
    /// The hour, and whether the sun is on, that the shadow is drawn for.
    light: Vec2,
    news: News,
}

/// What is new in the album.
#[derive(Default)]
struct News {
    cuttings: Vec<Cutting>,
    palettes: Vec<(u16, Arc<Key>)>,
    /// The rows of the table with a new look in them, a bit each.
    looks: u64,
}

/// A part of a sheet, and where in the album it goes.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Cutting {
    sheet: AssetId<Image>,
    from: UVec2,
    size: UVec2,
    to: UVec3,
}

impl FromWorld for Album {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        let mut texture = |width: u32, height: u32, layers: u32, format: TextureFormat| {
            images.add(Image::new_uninit(
                Extent3d {
                    width,
                    height,
                    depth_or_array_layers: layers,
                },
                TextureDimension::D2,
                format,
                RenderAssetUsages::default(),
            ))
        };
        let across = (LOOKS_IN_ROW * TEXELS) as u32;
        let down = (LOOKS / LOOKS_IN_ROW) as u32;
        Self {
            cells: texture(SIDE, SIDE, LAYERS, TextureFormat::R8Unorm),
            palettes: texture(256, PALETTES, 1, TextureFormat::Rgba8UnormSrgb),
            looks: texture(across, down, 1, TextureFormat::Rgba32Uint),
            room: Room {
                layers: vec![[0; SQUARES]; LAYERS as usize],
                last: 0,
            },
            places: vec![Place::FREE; LOOKS],
            free: (SHADOW + 1..LOOKS as u16).collect(),
            held: HashMap::default(),
            rows: HashMap::default(),
            table: vec![[0; TEXELS * 4]; LOOKS],
            frame: 1,
            editions: 0,
            crowded: false,
            light: Vec2::ZERO,
            // Nothing is what is drawn at the first place, and the texture
            // has to say so.
            news: News {
                looks: 1,
                ..default()
            },
        }
    }
}

impl Album {
    /// A new frame: nobody is drawn from anything yet.
    pub(super) fn turn(&mut self) {
        self.frame += 1;
    }

    /// Light the shadow at units' feet for this `hour`.
    pub(super) fn light(&mut self, hour: f32, on: bool) {
        let light = Vec2::new(hour, f32::from(on));
        if light == self.light {
            return;
        }
        self.light = light;
        let size = super::FootShadow::SIZE;
        let numbers = [
            [light.x, light.y, 0.0, 0.0],
            [size.x, size.y, 0.0, 0.0],
            [0.0, 0.0, 1.0, 1.0],
        ];
        let row = &mut self.table[usize::from(SHADOW)];
        for (to, number) in row.iter_mut().zip(numbers.as_flattened()) {
            *to = number.to_bits();
        }
        row[TEXELS * 4 - 1] = u32::MAX;
        self.news.looks |= 1;
    }

    /// Whether the look given out as `edition` still has the `place`. Then it
    /// keeps it for this frame.
    pub(super) fn keep(&mut self, place: u16, edition: u32) -> bool {
        let place = &mut self.places[usize::from(place)];
        let kept = edition != 0 && place.edition == edition;
        if kept {
            place.needed = self.frame;
        }
        kept
    }

    /// The place of `look`, if it has one. It keeps it for this frame.
    pub(super) fn find(&mut self, look: &Look) -> Option<Given> {
        let number = *self.held.get(look)?;
        let place = &mut self.places[usize::from(number)];
        place.needed = self.frame;
        Some(Given {
            place: number,
            edition: place.edition,
            shown: place.shown,
        })
    }

    /// Give `look` a place, to be copied there from its `sheet`. `None` if
    /// there is no room: the next frame may have some.
    pub(super) fn add(&mut self, look: &Look, sheet: &Sheet) -> Option<Given> {
        let (first, last) = look.texels(sheet);
        let texels = last - first + 1;
        let size = (texels + SQUARE - 1) / SQUARE;
        let row = self.palette(look.sheet, sheet)?;
        let at = loop {
            let room = (!self.free.is_empty()).then(|| self.room.take(size));
            match room.flatten() {
                Some(at) => break at,
                None => {
                    if !self.make_room() {
                        return None;
                    }
                }
            }
        };
        let number = self.free.pop_first()?;
        self.editions += 1;
        self.places[usize::from(number)] = Place {
            edition: self.editions,
            look: Some(*look),
            at,
            size,
            shown: look.shown(first, last),
            needed: self.frame,
        };
        self.held.insert(*look, number);

        let to = at * UVec3::new(SQUARE, SQUARE, 1);
        self.news.cuttings.push(Cutting {
            sheet: look.sheet,
            from: first,
            size: texels,
            to,
        });
        let pair = |numbers: UVec2| numbers.x | (numbers.y << 16);
        let [r, g, b] = look.tint;
        let [q0, q1, q2, q3] = look.quad;
        let [c0, c1, c2, c3] = look.cell;
        #[rustfmt::skip]
        let described = [
            r, g, b, 0,
            q0, q1, q2, q3,
            c0, c1, c2, c3,
            pair(first), pair(last), pair(to.xy()), to.z | (u32::from(row) << 8),
        ];
        self.table[usize::from(number)] = described;
        self.news.looks |= 1 << (usize::from(number) / LOOKS_IN_ROW);
        self.find(look)
    }

    /// The row of the `sheet`'s palette. It is brought in if it isn't there.
    fn palette(&mut self, id: AssetId<Image>, sheet: &Sheet) -> Option<u16> {
        if let Some(&row) = self.rows.get(&id) {
            return Some(row);
        }
        if self.rows.len() == PALETTES as usize {
            self.forget_palettes();
        }
        let row = if self.rows.is_empty() {
            0
        } else {
            let taken: BTreeSet<u16> = self.rows.values().copied().collect();
            (0..PALETTES as u16).find(|row| !taken.contains(row))?
        };
        self.rows.insert(id, row);
        self.news.palettes.push((row, sheet.key.clone()));
        Some(row)
    }

    /// Forget the palettes that nothing in the album is drawn with.
    fn forget_palettes(&mut self) {
        let used: bevy::platform::collections::HashSet<AssetId<Image>> =
            self.held.keys().map(|look| look.sheet).collect();
        self.rows.retain(|sheet, _| used.contains(sheet));
    }

    /// Let go of the quarter of the looks that were needed least of late, and
    /// have layers added if that is a pity. False if every look is needed in
    /// this very frame.
    fn make_room(&mut self) -> bool {
        let frame = self.frame;
        let mut idle: Vec<(u32, u16)> = self
            .held
            .values()
            .map(|&number| (self.places[usize::from(number)].needed, number))
            .filter(|&(needed, _)| needed != frame)
            .collect();
        idle.sort_unstable();
        idle.truncate(self.held.len().div_ceil(4));
        // If it is places that are missing, layers wouldn't help.
        self.crowded |= !self.free.is_empty()
            && idle
                .last()
                .is_none_or(|&(needed, _)| frame - needed < RECENT);
        for &(_, number) in &idle {
            self.let_go(number);
        }
        !idle.is_empty()
    }

    fn let_go(&mut self, number: u16) {
        let place = std::mem::replace(&mut self.places[usize::from(number)], Place::FREE);
        if let Some(look) = place.look {
            self.held.remove(&look);
            self.room.give_back(place.at, place.size);
            self.free.insert(number);
        }
    }

    /// Let go of everything: a sheet has changed.
    pub(super) fn empty(&mut self) {
        for number in 0..LOOKS as u16 {
            self.let_go(number);
        }
        self.rows.clear();
    }

    /// Give the album more layers if it could do with them. Whatever is drawn
    /// from it must then be bound to it anew.
    pub(super) fn grow(&mut self, images: &mut Assets<Image>) -> bool {
        let layers = self.room.layers.len() as u32;
        if !std::mem::take(&mut self.crowded) || layers == MOST_LAYERS {
            return false;
        }
        let Some(mut cells) = images.get_mut(&self.cells) else {
            return false;
        };
        let layers = (layers * 2).min(MOST_LAYERS);
        // The engine copies what is there into the new texture.
        cells.resize_in_place(Extent3d {
            width: SIDE,
            height: SIDE,
            depth_or_array_layers: layers,
        });
        self.room.layers.resize(layers as usize, [0; SQUARES]);
        true
    }

    /// Hand over what is new.
    fn tell(&mut self, chip: &mut Pending) {
        let news = std::mem::take(&mut self.news);
        chip.cells = self.cells.id();
        chip.palettes = self.palettes.id();
        chip.looks = self.looks.id();
        chip.cuttings
            .extend(news.cuttings.into_iter().map(|cutting| (cutting, true)));
        chip.colours.extend(news.palettes);
        for row in 0..LOOKS / LOOKS_IN_ROW {
            if news.looks & (1 << row) != 0 {
                let looks = &self.table[row * LOOKS_IN_ROW..][..LOOKS_IN_ROW];
                let numbers = looks.as_flattened().iter();
                let bytes = numbers.flat_map(|number| number.to_le_bytes());
                chip.rows.push((row as u32, bytes.collect()));
            }
        }
    }
}

/// What the graphics chip has yet to be told of the album.
#[derive(Resource, Default)]
struct Pending {
    cells: AssetId<Image>,
    palettes: AssetId<Image>,
    looks: AssetId<Image>,
    /// With whether it is their first frame.
    cuttings: Vec<(Cutting, bool)>,
    colours: Vec<(u16, Arc<Key>)>,
    rows: Vec<(u32, Vec<u8>)>,
}

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Album>();
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
        return;
    };
    render_app
        .init_resource::<Pending>()
        .add_systems(ExtractSchedule, take_news)
        .add_systems(
            Render,
            (
                album_is_there
                    .in_set(RenderSystems::PrepareAssets)
                    .after(prepare_assets::<GpuImage>)
                    .before(prepare_erased_assets::<MeshMaterial2d<SheetMaterial>>),
                write.in_set(RenderSystems::PrepareResources),
            ),
        )
        .add_systems(Core2d, copy_cells.in_set(Core2dSystems::Prepass));
}

/// Keeps an order that the engine leaves open. An album that has grown is
/// another texture, and the material is bound to it in the same frame. If
/// that came before the texture is made, units would go on being drawn from
/// the old one, and those with a place in the new layers from whatever the
/// old one has in its last.
fn album_is_there() {}

fn take_news(mut main: ResMut<MainWorld>, mut pending: ResMut<Pending>) {
    main.resource_mut::<Album>().tell(&mut pending);
}

/// Write the palettes that are new, and the descriptions.
fn write(
    mut pending: ResMut<Pending>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
) {
    let Pending {
        palettes,
        looks,
        colours,
        rows,
        ..
    } = &mut *pending;
    let row_of = |texture: &GpuImage, row: u32, bytes: &[u8]| {
        let width = texture.texture_descriptor.size.width;
        queue.write_texture(
            TexelCopyTextureInfo {
                origin: Origin3d { x: 0, y: row, z: 0 },
                ..texture.texture.as_image_copy()
            },
            bytes,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(bytes.len() as u32),
                rows_per_image: None,
            },
            Extent3d {
                width,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
    };
    if let Some(texture) = images.get(*palettes) {
        for (row, key) in colours.drain(..) {
            row_of(texture, u32::from(row), &key.palette);
        }
    }
    if let Some(texture) = images.get(*looks) {
        for (row, bytes) in rows.drain(..) {
            row_of(texture, row, &bytes);
        }
    }
}

/// Copy the cells that are new out of their sheets.
fn copy_cells(
    mut context: RenderContext,
    mut pending: ResMut<Pending>,
    images: Res<RenderAssets<GpuImage>>,
) {
    let Pending {
        cells, cuttings, ..
    } = &mut *pending;
    let Some(album) = images.get(*cells).filter(|_| !cuttings.is_empty()) else {
        return;
    };
    let encoder = context.command_encoder();
    cuttings.retain_mut(|(copy, first)| {
        let Some(sheet) = images.get(copy.sheet) else {
            // It may be there in the next frame. If not, it was let go of.
            return std::mem::take(first);
        };
        let origin = |x, y, z| Origin3d { x, y, z };
        encoder.copy_texture_to_texture(
            TexelCopyTextureInfo {
                origin: origin(copy.from.x, copy.from.y, 0),
                ..sheet.texture.as_image_copy()
            },
            TexelCopyTextureInfo {
                origin: origin(copy.to.x, copy.to.y, copy.to.z),
                ..album.texture.as_image_copy()
            },
            Extent3d {
                width: copy.size.x,
                height: copy.size.y,
                depth_or_array_layers: 1,
            },
        );
        false
    });
}

#[cfg(test)]
impl Album {
    /// Have it want more layers.
    pub(super) fn crowd(&mut self) {
        self.crowded = true;
    }

    /// What a thing with this `tag` is drawn from: which sheet, and the part
    /// of it in texels. `None` if from nothing.
    pub(super) fn drawn_from(&self, tag: u32) -> Option<(AssetId<Image>, Rect)> {
        let look = self.places[(tag & 0xffff) as usize].look?;
        let [x, y, width, height] = look.cell.map(f32::from_bits);
        Some((look.sheet, Rect::new(x, y, x + width, y + height)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::uuid::Uuid;

    /// Four headings of four frames each, 40 by 50 pixels.
    fn grid() -> TextureAtlasLayout {
        TextureAtlasLayout::from_grid(UVec2::new(40, 50), 4, 4, None, None)
    }

    const SHEET: UVec2 = UVec2::new(160, 200);

    fn sheet_id(number: u32) -> AssetId<Image> {
        AssetId::Uuid {
            uuid: Uuid::from_u128(u128::from(number) + 1),
        }
    }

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

    fn look(index: usize) -> Look {
        Look::of(&cell(index), &Anchor::CENTER, Some(&grid()), SHEET)
    }

    fn album() -> (Album, Assets<Image>) {
        let mut world = World::new();
        world.insert_resource(Assets::<Image>::default());
        let album = Album::from_world(&mut world);
        (album, world.remove_resource().unwrap())
    }

    /// The whole of a `side` texels large sheet.
    fn whole(number: u32, side: u32) -> (Look, UVec2) {
        let size = UVec2::splat(side);
        let look = Look::of(&Sprite::default(), &Anchor::CENTER, None, size);
        let sheet = sheet_id(number);
        (Look { sheet, ..look }, size)
    }

    fn add(album: &mut Album, (look, size): (Look, UVec2)) -> Option<Given> {
        let key = &Arc::<Key>::default();
        album.add(&look, &Sheet { size, key })
    }

    #[test]
    fn a_look_is_the_cell_in_its_place_and_size() {
        let grid = grid();
        let anchor = Anchor(Vec2::new(0.125, -0.25));
        for index in 0..16 {
            let look = Look::of(&cell(index), &anchor, Some(&grid), SHEET);
            let [x, y, width, height] = look.cell.map(f32::from_bits);
            let from = Rect::new(x, y, x + width, y + height);
            assert_eq!(from, grid.textures[index].as_rect());
            // Held by a point right of its middle and near its foot.
            assert_eq!(look.quad.map(f32::from_bits), [20.0, 25.0, -2.5, 6.25]);
        }
        // Brighter than white, as a player's colour may be.
        let color = Color::LinearRgba(LinearRgba::new(1.3, 0.2, 0.0, 1.0));
        let bright = Sprite { color, ..cell(3) };
        let bright = Look::of(&bright, &anchor, Some(&grid), SHEET);
        assert_eq!(bright.tint.map(f32::from_bits), [1.3, 0.2, 0.0]);
        // Fading changes only the tag.
        let color = Color::WHITE.with_alpha(0.5);
        let faint = Sprite { color, ..cell(3) };
        assert_eq!(
            Look::of(&faint, &Anchor::CENTER, Some(&grid), SHEET),
            look(3)
        );
        assert_eq!([tag(9, 1.0), tag(9, 0.5)], [0xffff_0009, 0x8000_0009]);
        assert_eq!(tag(9, 1.4), tag(9, 1.0));
    }

    #[test]
    fn a_ship_going_under_shows_the_top_of_its_cell() {
        let grid = grid();
        // `casualties` cuts the cell out of the whole sheet.
        let whole = grid.textures[6].as_rect();
        let part = Rect::from_corners(whole.min, whole.min + Vec2::new(40.0, 12.5));
        let sinking = Sprite {
            rect: Some(part),
            texture_atlas: None,
            ..cell(0)
        };
        let shown = [part.min.x, part.min.y, 40.0, 12.5];
        let look = Look::of(&sinking, &Anchor::CENTER, None, SHEET);
        assert_eq!(look.cell.map(f32::from_bits), shown);
        // A part of an atlas cell is measured from that cell.
        let sinking = Sprite {
            rect: Some(Rect::new(0.0, 0.0, 40.0, 12.5)),
            ..cell(6)
        };
        let look = Look::of(&sinking, &Anchor::CENTER, Some(&grid), SHEET);
        assert_eq!(look.cell.map(f32::from_bits), shown);
        let key = &Arc::<Key>::default();
        let texels = look.texels(&Sheet { size: SHEET, key });
        assert_eq!(texels, (UVec2::new(79, 49), UVec2::new(120, 63)));
    }

    #[test]
    fn only_what_shows_of_a_cell_is_kept_and_counts() {
        let (mut album, _) = album();
        // Of the cell from 40 to 80 across and 50 to 100 down, only the block
        // from 48 to 64 each way has anything on it.
        let mut texels = vec![0; (SHEET.x * SHEET.y) as usize];
        texels[(55 * SHEET.x + 60) as usize] = 1;
        let mut key = Key::default();
        for rows in texels.chunks(super::super::ink::BLOCK * SHEET.x as usize) {
            key.ink.note(rows, SHEET.x as usize, 0);
        }
        let key = &Arc::new(key);
        let anchor = Anchor(Vec2::new(0.1, -0.3));
        let look = Look::of(&cell(5), &anchor, Some(&grid()), SHEET);
        let sheet = Sheet { size: SHEET, key };
        let given = album.add(&look, &sheet).unwrap();
        let cutting = *album.news.cuttings.last().unwrap();
        assert_eq!(
            (cutting.from, cutting.size),
            (UVec2::new(47, 49), UVec2::new(18, 16))
        );
        // Half the cell's size on the map, with its middle at (-2, 7.5).
        let left = -2.0 - 10.0 + 3.5;
        let top = 7.5 + 12.5;
        let shown = Rect::new(left, top - 7.5, left + 9.0, top);
        assert!(given.shown.min.abs_diff_eq(shown.min, 1e-4), "{given:?}");
        assert!(given.shown.max.abs_diff_eq(shown.max, 1e-4), "{given:?}");
        assert_eq!(album.find(&look), Some(given));
    }

    #[test]
    fn the_material_is_bound_to_an_album_that_has_grown() {
        type Material = MeshMaterial2d<SheetMaterial>;
        // The engine may have the two either way round.
        for texture_first in [false, true] {
            let mut app = App::new();
            app.init_resource::<Assets<Image>>();
            let mut render_app = SubApp::new();
            render_app.init_schedule(Render);
            if texture_first {
                render_app.add_systems(Render, prepare_assets::<GpuImage>);
            }
            render_app.add_systems(Render, prepare_erased_assets::<Material>);
            if !texture_first {
                render_app.add_systems(Render, prepare_assets::<GpuImage>);
            }
            app.insert_sub_app(RenderApp, render_app);
            plugin(&mut app);
            let world = app.sub_app_mut(RenderApp).world_mut();
            world.schedule_scope(Render, |world, schedule| {
                schedule.initialize(world).unwrap();
                let turn = |wanted: std::any::TypeId| {
                    let mut systems = schedule.systems().unwrap();
                    systems.position(|(_, system)| system.system_type() == wanted)
                };
                let texture = IntoSystem::into_system(prepare_assets::<GpuImage>);
                let material = IntoSystem::into_system(prepare_erased_assets::<Material>);
                let texture = turn(texture.system_type()).unwrap();
                assert!(texture < turn(material.system_type()).unwrap());
            });
        }
    }

    /// What `shaders/sheet.wesl` finds where the sheet has `texel`: which
    /// texel of the album, in which layer.
    fn found(album: &Album, place: u16, texel: IVec2) -> IVec3 {
        let row = album.table[usize::from(place)];
        let pair = |number: u32| IVec2::new((number & 0xffff) as i32, (number >> 16) as i32);
        let [first, last, to] = [row[12], row[13], row[14]].map(pair);
        let within = texel.clamp(first, last) + (to - first);
        within.extend((row[15] & 0xff) as i32)
    }

    #[test]
    fn the_shader_finds_every_texel_of_a_cell_and_the_ones_around_it() {
        let (mut album, _) = album();
        let mut there = std::collections::HashMap::new();
        for index in [0, 5, 15] {
            let look = look(index);
            let place = add(&mut album, (look, SHEET)).unwrap().place;
            let copy = *album.news.cuttings.last().unwrap();
            let row = album.table[usize::from(place)];
            assert_eq!(row[4..8], look.quad);
            assert_eq!(row[8..12], look.cell);
            let cell = grid().textures[index].as_irect();
            for y in cell.min.y - 1..=cell.max.y {
                for x in cell.min.x - 1..=cell.max.x {
                    let texel = IVec2::new(x, y);
                    // At its edge, a sheet goes on as it is there.
                    let on_sheet = texel.clamp(IVec2::ZERO, SHEET.as_ivec2() - 1);
                    let inside = on_sheet - copy.from.as_ivec2();
                    assert!(inside.cmpge(IVec2::ZERO).all());
                    assert!(inside.cmplt(copy.size.as_ivec2()).all());
                    let to = copy.to.as_ivec3() + inside.extend(0);
                    assert_eq!(found(&album, place, texel), to, "{texel} of cell {index}");
                    // Nothing else is kept there.
                    let before = there.insert(to, (index, on_sheet));
                    assert!(before.is_none_or(|it| it == (index, on_sheet)));
                }
            }
        }
    }

    #[test]
    fn room_is_given_out_once_until_it_is_given_back() {
        let mut room = Room {
            layers: vec![[0; SQUARES]; 2],
            last: 0,
        };
        let mut seed = 11_u32;
        let mut random = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % most
        };
        let mut taken: Vec<(UVec3, UVec2)> = Vec::new();
        let mut squares = vec![false; 2 * SQUARES * SQUARES];
        let each = |at: UVec3, size: UVec2| {
            let rows = at.y..at.y + size.y;
            rows.flat_map(move |y| (at.x..at.x + size.x).map(move |x| (x, y)))
                .map(move |(x, y)| {
                    at.z as usize * SQUARES * SQUARES + y as usize * SQUARES + x as usize
                })
        };
        let mut full = 0;
        for _ in 0..4000 {
            if random(5) < 2 && !taken.is_empty() {
                let (at, size) = taken.swap_remove(random(taken.len() as u32) as usize);
                room.give_back(at, size);
                each(at, size).for_each(|square| squares[square] = false);
                continue;
            }
            let size = UVec2::new(1 + random(12), 1 + random(12));
            let Some(at) = room.take(size) else {
                full += 1;
                let most = UVec2::splat(SQUARES as u32) - size;
                for z in 0..2 {
                    for (x, y) in (0..=most.y).flat_map(|y| (0..=most.x).map(move |x| (x, y))) {
                        let taken = each(UVec3::new(x, y, z), size).any(|square| squares[square]);
                        assert!(taken, "there was room at {x} {y} {z} for {size}");
                    }
                }
                continue;
            };
            assert!((at.xy() + size).cmple(UVec2::splat(SQUARES as u32)).all());
            for square in each(at, size) {
                assert!(!std::mem::replace(&mut squares[square], true));
            }
            taken.push((at, size));
        }
        assert!(full > 100, "it was full only {full} times");
        // The largest there is, and one larger.
        let mut room = Room {
            layers: vec![[0; SQUARES]],
            last: 0,
        };
        let all = UVec2::splat(SQUARES as u32);
        assert_eq!(room.take(all + UVec2::X), None);
        assert_eq!(room.take(all), Some(UVec3::ZERO));
        assert_eq!(room.take(UVec2::ONE), None);
    }

    #[test]
    fn everyone_of_a_look_shares_its_place_and_it_is_copied_once() {
        let (mut album, _) = album();
        assert_eq!(album.find(&look(3)), None);
        let given = add(&mut album, (look(3), SHEET)).unwrap();
        assert!(given.place > SHADOW);
        album.turn();
        assert_eq!(album.find(&look(3)), Some(given));
        assert!(album.keep(given.place, given.edition));
        let other = add(&mut album, (look(4), SHEET)).unwrap();
        assert!(other.place != given.place && other.edition != given.edition);
        assert_eq!(album.news.cuttings.len(), 2);
        // They are of one sheet, and so of one palette.
        assert_eq!(album.news.palettes.len(), 1);
        // Nobody ever has the first place, where there is nothing.
        assert!(!album.keep(0, 0));
    }

    /// Looks of `side` texels a side, new ones each time.
    fn looks(side: u32) -> impl Iterator<Item = (Look, UVec2)> {
        (0..).map(move |number| whole(number, side))
    }

    /// As many squares as a layer has across take a fourth of it.
    const QUARTER: u32 = SIDE / 2;

    #[test]
    fn what_is_in_view_keeps_its_place_and_the_rest_makes_room() {
        let (mut album, mut images) = album();
        let mut looks = looks(QUARTER);
        // It is full after four a layer, all of them in view.
        let fit = 4 * LAYERS as usize;
        let first: Vec<_> = looks.by_ref().take(fit).collect();
        let given: Vec<_> = first
            .iter()
            .map(|&look| add(&mut album, look).unwrap())
            .collect();
        let next = looks.next().unwrap();
        assert_eq!(add(&mut album, next), None);
        // Then it is to have more layers, which hold as many again.
        assert!(album.grow(&mut images) && !album.grow(&mut images));
        let layers = |images: &Assets<Image>, album: &Album| {
            let cells = images.get(&album.cells).unwrap();
            assert!(cells.copy_on_resize);
            cells.texture_descriptor.size.depth_or_array_layers
        };
        assert_eq!(layers(&images, &album), 2 * LAYERS);
        assert!(add(&mut album, next).is_some());
        for given in &given {
            assert!(album.keep(given.place, given.edition));
        }
        for look in looks.by_ref().take(fit - 1) {
            assert!(add(&mut album, look).is_some());
        }

        // A while later only the first few are still in view. The ones not
        // seen for longest go, a quarter of them all.
        album.frame += RECENT;
        for given in &given[..2] {
            assert!(album.keep(given.place, given.edition));
        }
        // Somebody new comes into view who looks like the third.
        assert_eq!(album.find(&first[2].0), Some(given[2]));
        assert!(add(&mut album, looks.next().unwrap()).is_some());
        assert!(!album.grow(&mut images), "nobody misses them");
        let there = given
            .iter()
            .map(|given| album.keep(given.place, given.edition));
        let there: Vec<bool> = there.collect();
        assert_eq!(there[..3], [true; 3]);
        let gone = 2 * fit / 4;
        assert_eq!(there.iter().filter(|there| !**there).count(), gone);
        // Whoever has the place now, it isn't the one who left.
        assert!(looks
            .by_ref()
            .take(gone - 1)
            .all(|look| add(&mut album, look).is_some()));
        assert!(!album.keep(given[4].place, given[4].edition));

        // What was in view just now goes too if it must, but then more layers
        // are due, up to a point.
        for _ in 0..200 {
            album.turn();
            assert!(add(&mut album, looks.next().unwrap()).is_some());
            album.grow(&mut images);
        }
        assert_eq!(layers(&images, &album), MOST_LAYERS);
        assert_eq!(album.room.layers.len(), MOST_LAYERS as usize);
    }

    #[test]
    fn a_palette_stays_for_as_long_as_something_is_drawn_with_it() {
        let (mut album, _) = album();
        let mut rows = std::collections::HashMap::new();
        let first = whole(0, 8);
        add(&mut album, first).unwrap();
        // More sheets than there are rows. A match lets go of them as it goes.
        for look in looks(8).skip(1).take(2 * PALETTES as usize) {
            album.turn();
            assert!(album.find(&first.0).is_some());
            let place = add(&mut album, look).unwrap().place;
            let row = album.table[usize::from(place)][15] >> 8;
            assert!(row < PALETTES);
            assert_eq!(album.news.palettes.last().unwrap().0, row as u16);
            // Whoever is drawn with it is of its sheet.
            for (look, &number) in &album.held {
                let theirs = album.table[usize::from(number)][15] >> 8;
                assert_eq!(
                    theirs == row,
                    look.sheet == rows_sheet(&album, row),
                    "{row}"
                );
            }
            rows.insert(row, look.0.sheet);
            if album.held.len() > 40 {
                let others: Vec<u16> = album.held.values().copied().collect();
                for number in others {
                    if album.places[usize::from(number)].look != Some(first.0) {
                        album.let_go(number);
                    }
                }
            }
        }
        assert_eq!(rows.len(), PALETTES as usize - 1);
        let mine = album.rows[&first.0.sheet];
        assert!(!rows.contains_key(&u32::from(mine)));
    }

    /// The sheet whose palette is in `row`.
    fn rows_sheet(album: &Album, row: u32) -> AssetId<Image> {
        let mut rows = album.rows.iter();
        *rows.find(|(_, it)| u32::from(**it) == row).unwrap().0
    }

    #[test]
    fn the_chip_is_told_what_is_new_and_nothing_twice() {
        let (mut album, _) = album();
        let mut pending = Pending::default();
        album.tell(&mut pending);
        // That there is nothing at the first place.
        assert_eq!(pending.rows.len(), 1);
        assert_eq!(pending.rows[0], (0, vec![0; LOOKS_IN_ROW * TEXELS * 16]));

        // The shadow at the second is a rectangle of its own size.
        album.light(9.25, true);
        for look in looks(8).take(LOOKS_IN_ROW) {
            add(&mut album, look).unwrap();
        }
        let mut pending = Pending::default();
        album.tell(&mut pending);
        assert_eq!((pending.cuttings.len(), pending.colours.len()), (64, 64));
        let rows: Vec<u32> = pending.rows.iter().map(|row| row.0).collect();
        assert_eq!(rows, [0, 1]);
        let number = |place: usize, at: usize| {
            let (row, at) = (place / LOOKS_IN_ROW, place % LOOKS_IN_ROW * 16 + at);
            let bytes = &pending.rows[row].1[at * 4..][..4];
            u32::from_le_bytes(bytes.try_into().unwrap())
        };
        let shadow = |at: usize| f32::from_bits(number(usize::from(SHADOW), at));
        assert_eq!([0, 1, 4, 5].map(shadow), [9.25, 1.0, 84.0, 40.0]);
        assert_eq!([8, 9, 10, 11].map(shadow), [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(number(usize::from(SHADOW), 15), u32::MAX);
        for place in 2..2 + LOOKS_IN_ROW {
            let row = album.table[place];
            assert!((0..16).all(|at| number(place, at) == row[at]));
            assert_ne!(row[15], u32::MAX);
        }

        let mut pending = Pending::default();
        album.light(9.25, true);
        album.tell(&mut pending);
        assert!(pending.cuttings.is_empty() && pending.colours.is_empty());
        assert!(pending.rows.is_empty());
        album.light(9.26, true);
        album.tell(&mut pending);
        assert_eq!(pending.rows.len(), 1);
        // A sheet that has changed is copied again.
        album.empty();
        assert_eq!(album.find(&whole(0, 8).0), None);
        assert!(add(&mut album, whole(0, 8)).is_some());
        assert_eq!(
            (album.news.cuttings.len(), album.news.palettes.len()),
            (1, 1)
        );
    }
}
