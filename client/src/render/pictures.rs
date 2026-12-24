//! Pictures that are read whole: buildings and trees, the ground and the
//! light on it, portraits, the menus' paintings. (Unit sheets come another
//! way: `render::sheets`.)
//!
//! [`PictureLoader`] takes the place of the engine's loader, which unpacks a
//! picture on the thread that reads it. On desktop that is as good a place as
//! any, and it does the same. A page has one thread, and a single building
//! holds the game up there for 20 ms on a fast computer. So in the browser
//! `helpers` unpack pictures beside the game, and it only takes in their
//! pixels, as each frame has time for them (`render::decoding`). Where that
//! can't be done, the game unpacks them itself.
//!
//! The pixels are gone from main memory once they are on the graphics chip.
//! What the game has to know of some, it asks for with [`COVER`].

#[cfg(target_arch = "wasm32")]
mod helpers;

use std::collections::HashMap;
#[cfg(target_arch = "wasm32")]
use std::ffi::OsStr;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use bevy::asset::io::Reader;
use bevy::asset::{AssetLoader, AssetPath, LoadContext, RenderAssetUsages};
use bevy::image::{CompressedImageFormats, ImageLoader, ImageLoaderError, ImageLoaderSettings};
use bevy::prelude::*;

/// Asked for along with how a picture is used
/// (`ImageLoaderSettings::asset_usage`): to keep where it is solid
/// ([`Covers`]).
pub const COVER: RenderAssetUsages = RenderAssetUsages::from_bits_retain(1 << 7);

/// Where a picture is solid, at two bits a texel: a sixteenth of its pixels.
#[derive(Debug, PartialEq)]
pub struct Cover {
    size: UVec2,
    /// Four texels a byte, the first in the lowest bits: whether it
    /// [hides](Self::hides) what is behind it, then whether it is
    /// [solid](Self::solid).
    texels: Vec<u8>,
}

impl Cover {
    /// Of RGBA `pixels`, a byte a channel.
    pub fn of(pixels: &[u8], size: UVec2) -> Self {
        let four = |pixels: &[u8]| {
            pixels.chunks_exact(4).rev().fold(0, |four, texel| {
                four << 2 | u8::from(texel[3] > 208) << 1 | u8::from(texel[3] > 128)
            })
        };
        Self {
            size,
            texels: pixels.chunks(16).map(four).collect(),
        }
    }

    /// Of an image that still has its pixels.
    fn of_image(image: &Image) -> Option<Self> {
        use bevy::render::render_resource::TextureFormat::{Rgba8Unorm, Rgba8UnormSrgb};
        match image.texture_descriptor.format {
            Rgba8Unorm | Rgba8UnormSrgb => Some(Self::of(image.data.as_ref()?, image.size())),
            _ => None,
        }
    }

    pub fn size(&self) -> UVec2 {
        self.size
    }

    fn at(&self, texel: UVec2) -> u8 {
        if texel.cmpge(self.size).any() {
            return 0;
        }
        let texel = (texel.y * self.size.x + texel.x) as usize;
        let four = self.texels.get(texel / 4).copied().unwrap_or_default();
        four >> (texel % 4 * 2) & 0b11
    }

    /// Whether the picture is mostly opaque at `uv` (0..1, from the top left).
    pub fn hides(&self, uv: Vec2) -> bool {
        uv.cmpge(Vec2::ZERO).all()
            && uv.cmplt(Vec2::ONE).all()
            && self.at((uv * self.size.as_vec2()).as_uvec2()) & 0b01 != 0
    }

    /// Whether a texel is all but opaque, and so no soft edge either.
    pub fn solid(&self, x: u32, y: u32) -> bool {
        self.at(UVec2::new(x, y)) & 0b10 != 0
    }
}

/// The covers of the pictures loaded with [`COVER`], for as long as anything
/// holds those.
#[derive(Resource, Clone, Default)]
pub struct Covers(Arc<RwLock<HashMap<AssetId<Image>, Cover>>>);

impl Covers {
    pub fn read(&self) -> RwLockReadGuard<'_, HashMap<AssetId<Image>, Cover>> {
        self.0.read().unwrap_or_else(PoisonError::into_inner)
    }

    /// Keep the `cover` of the picture at `path`, unless it has been let go
    /// of meanwhile.
    fn keep(&self, server: &AssetServer, path: &AssetPath, cover: Cover) {
        // Held before the look at what is still there: `let_go` waits for it.
        let mut covers = self.0.write().unwrap_or_else(PoisonError::into_inner);
        let ids = server.get_path_ids(path);
        if let Some(id) = ids.into_iter().find_map(|id| id.try_typed().ok()) {
            covers.insert(id, cover);
        }
    }

    /// Have a picture's cover there without loading it.
    #[cfg(test)]
    pub fn put(&self, id: AssetId<Image>, cover: Cover) {
        self.0.write().unwrap().insert(id, cover);
    }
}

fn let_go(covers: Res<Covers>, mut events: MessageReader<AssetEvent<Image>>) {
    for event in events.read() {
        if let AssetEvent::Unused { id } = event {
            let mut covers = covers.0.write().unwrap_or_else(PoisonError::into_inner);
            covers.remove(id);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn tell_helpers(
    state: Res<State<crate::game_state::GameState>>,
    loading: Res<super::MatchArtLoading>,
    mut told: Local<bool>,
) {
    use super::decoding::Pressure;
    let playing = Pressure::of(&state, &loading) == Pressure::Play;
    if std::mem::replace(&mut *told, playing) != playing {
        helpers::play(playing);
    }
}

/// Reads PNG and WebP pictures.
#[derive(TypePath)]
struct PictureLoader {
    engine: ImageLoader,
    server: AssetServer,
    covers: Covers,
}

impl PictureLoader {
    /// Unpack a picture here and now, as the engine does.
    async fn unpack(
        &self,
        file: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        covered: bool,
        context: &mut LoadContext<'_>,
    ) -> Result<(Image, Option<Cover>), ImageLoaderError> {
        let image = self.engine.load(file, settings, context).await?;
        let cover = covered.then(|| Cover::of_image(&image)).flatten();
        Ok((image, cover))
    }

    #[cfg(not(target_arch = "wasm32"))]
    async fn read(
        &self,
        file: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        covered: bool,
        context: &mut LoadContext<'_>,
    ) -> Result<(Image, Option<Cover>), ImageLoaderError> {
        self.unpack(file, settings, covered, context).await
    }

    /// Have a helper unpack the picture, and take it in once a frame has time
    /// for it. If that can't be done, unpack it here, in its turn.
    #[cfg(target_arch = "wasm32")]
    async fn read(
        &self,
        file: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        covered: bool,
        context: &mut LoadContext<'_>,
    ) -> Result<(Image, Option<Cover>), ImageLoaderError> {
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).await?;
        let kind = context.path().path().extension().and_then(OsStr::to_str);
        let unpacked = helpers::unpack(&bytes, kind.unwrap_or_default(), settings, covered);
        if let Some(unpacked) = unpacked.await {
            super::decoding::turn(unpacked.texels()).await;
            return Ok(unpacked.take_in(settings));
        }
        super::decoding::turn(0).await;
        let mut file = bevy::asset::io::VecReader::new(bytes);
        self.unpack(&mut file, settings, covered, context).await
    }
}

impl AssetLoader for PictureLoader {
    type Asset = Image;
    type Settings = ImageLoaderSettings;
    type Error = ImageLoaderError;

    async fn load(
        &self,
        file: &mut dyn Reader,
        settings: &ImageLoaderSettings,
        context: &mut LoadContext<'_>,
    ) -> Result<Image, ImageLoaderError> {
        let covered = settings.asset_usage.contains(COVER);
        let mut settings = settings.clone();
        settings.asset_usage.remove(COVER);
        let (image, cover) = self.read(file, &settings, covered, context).await?;
        if let Some(cover) = cover {
            self.covers.keep(&self.server, context.path(), cover);
        }
        Ok(image)
    }

    fn extensions(&self) -> &[&str] {
        &["png", "webp"]
    }
}

pub(super) struct PicturePlugin;

impl Plugin for PicturePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Covers>().add_systems(Last, let_go);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(Update, tell_helpers);
    }

    /// The engine registers its own loader when it finishes, and the last one
    /// registered for a kind of file is the one that is asked.
    fn finish(&self, app: &mut App) {
        let Some(server) = app.world().get_resource::<AssetServer>().cloned() else {
            return;
        };
        let covers = app.world().resource::<Covers>().clone();
        app.register_asset_loader(PictureLoader {
            engine: ImageLoader::new(CompressedImageFormats::NONE),
            server,
            covers,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of these alphas.
    fn pixels(alphas: &[u8]) -> Vec<u8> {
        alphas.iter().flat_map(|&alpha| [9, 9, 9, alpha]).collect()
    }

    #[test]
    fn a_cover_tells_what_the_pixels_would() {
        // Rows that don't fill whole bytes, and every alpha there is.
        let size = UVec2::new(13, 20);
        let alphas: Vec<u8> = (0..size.x * size.y).map(|n| (n * 7 % 256) as u8).collect();
        let cover = Cover::of(&pixels(&alphas), size);
        for y in 0..size.y {
            for x in 0..size.x {
                let alpha = alphas[(y * size.x + x) as usize];
                let uv = (Vec2::new(x as f32, y as f32) + 0.5) / size.as_vec2();
                assert_eq!(cover.hides(uv), alpha > 128, "{x}, {y}: {alpha}");
                assert_eq!(cover.solid(x, y), alpha > 208, "{x}, {y}: {alpha}");
            }
        }
        assert_eq!(cover.texels.len(), (13 * 20usize).div_ceil(4));
    }

    #[test]
    fn nothing_is_covered_outside_a_picture() {
        let cover = Cover::of(&pixels(&[255; 6]), UVec2::new(3, 2));
        for uv in [(-0.1, 0.5), (0.5, -0.1), (1.0, 0.5), (0.5, 1.0)] {
            assert!(!cover.hides(uv.into()), "{uv:?}");
        }
        assert!(cover.solid(2, 1) && !cover.solid(3, 0) && !cover.solid(0, 2));
    }

    /// Loads a real building, the way the game does.
    #[test]
    fn a_building_leaves_its_cover_and_no_pixels() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: concat!(env!("CARGO_MANIFEST_DIR"), "/assets").to_owned(),
                ..default()
            },
            ImagePlugin::default(),
            PicturePlugin,
        ));
        app.finish();
        let path = "sprites/buildings/stable_base.png";
        let load = |app: &App, usage| -> Handle<Image> {
            app.world()
                .resource::<AssetServer>()
                .load_builder()
                .with_settings(move |settings: &mut ImageLoaderSettings| {
                    settings.asset_usage = usage;
                })
                .load(path)
        };
        let image = load(&app, RenderAssetUsages::RENDER_WORLD | COVER);
        let began = std::time::Instant::now();
        while !app.world().resource::<Assets<Image>>().contains(&image) {
            assert!(began.elapsed().as_secs() < 60, "the picture never came");
            app.update();
        }
        let covers = app.world().resource::<Covers>().clone();
        let loaded = app.world().resource::<Assets<Image>>().get(&image).unwrap();
        // The engine takes the pixels along and leaves none behind.
        assert_eq!(loaded.asset_usage, RenderAssetUsages::RENDER_WORLD);
        let expected = Cover::of(loaded.data.as_ref().unwrap(), loaded.size());
        assert_eq!(covers.read().get(&image.id()), Some(&expected));
        assert!(expected.texels.iter().any(|&four| four != 0));

        drop(image);
        for _ in 0..3 {
            app.update();
        }
        assert!(covers.read().is_empty());
    }
}
