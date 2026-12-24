//! Workers beside the page that unpack pictures for the game.
//!
//! Each runs the game's own module, compiled already, with memory of its own.
//! `main` leaves it at that in a worker, and all it is ever asked for is
//! [`unpack_picture`]. So a picture comes out of it exactly as the game would
//! unpack it, whatever the browser.
//!
//! The browsers' own decoder (`createImageBitmap`) is no way round this. Only
//! Chrome runs it beside the page. In Firefox and Safari the page stands
//! still meanwhile, for longer than the helpers take for it all, and before
//! September 2026 WebKit spoiled the colours of soft edges.
//!
//! `helpers.js` starts them and hands out the work.

use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormats, ImageFormatSetting, ImageLoaderSettings, ImageSampler, ImageType,
};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use js_sys::futures::JsFuture;
use js_sys::{Array, Promise, Uint8Array};
use wasm_bindgen::prelude::*;

use super::Cover;

#[wasm_bindgen(module = "/src/render/pictures/helpers.js")]
extern "C" {
    type Helpers;

    #[wasm_bindgen(constructor)]
    fn new(game: &str, module: JsValue) -> Helpers;

    /// Resolves to what [`unpack_picture`] gives, and to `undefined` if the
    /// game has to unpack the picture itself.
    #[wasm_bindgen(method)]
    fn unpack(this: &Helpers, file: Uint8Array, kind: &str, srgb: bool, covered: bool) -> Promise;

    /// The game has taken in a picture, and is done with its `pixels`. Only
    /// so many wait for that at once.
    #[wasm_bindgen(method)]
    fn taken(this: &Helpers, pixels: &Uint8Array);

    /// Whether a match goes on.
    #[wasm_bindgen(method)]
    fn play(this: &Helpers, on: bool);
}

#[wasm_bindgen]
extern "C" {
    /// The address of the script that starts the game.
    #[wasm_bindgen(thread_local_v2, js_namespace = ["import", "meta"], js_name = url)]
    static GAME: String;
}

thread_local! {
    static HELPERS: Helpers = Helpers::new(&GAME.with(Clone::clone), wasm_bindgen::module());
}

/// Helpers with nothing to do go while a match is played, and stay otherwise,
/// to be there when the next one opens.
pub fn play(on: bool) {
    HELPERS.with(|helpers| helpers.play(on));
}

fn format(srgb: bool) -> TextureFormat {
    if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    }
}

/// A picture that a helper has unpacked, still outside the game's memory.
pub struct Unpacked {
    size: UVec2,
    pixels: Uint8Array,
    cover: Option<Uint8Array>,
}

/// Have a helper unpack `file`. `None` if none can.
pub async fn unpack(
    file: &[u8],
    kind: &str,
    settings: &ImageLoaderSettings,
    covered: bool,
) -> Option<Unpacked> {
    // What else the engine's loader can do with a picture is left to it.
    if !matches!(settings.format, ImageFormatSetting::FromExtension)
        || settings.texture_format.is_some()
        || settings.array_layout.is_some()
        || !settings.expand_grayscale
    {
        return None;
    }
    let file = Uint8Array::from(file);
    let unpacked = HELPERS.with(|helpers| helpers.unpack(file, kind, settings.is_srgb, covered));
    let parts: Array = JsFuture::from(unpacked).await.ok()?.dyn_into().ok()?;
    let side = |part| parts.get(part).as_f64().map(|side| side as u32);
    Some(Unpacked {
        size: UVec2::new(side(0)?, side(1)?),
        pixels: parts.get(2).dyn_into().ok()?,
        cover: parts.get(3).dyn_into().ok(),
    })
}

impl Unpacked {
    pub fn texels(&self) -> u32 {
        self.size.element_product()
    }

    /// Copy the pixels into the game's memory, on their way to the graphics
    /// chip.
    pub fn take_in(self, settings: &ImageLoaderSettings) -> (Image, Option<Cover>) {
        let size = Extent3d {
            width: self.size.x,
            height: self.size.y,
            depth_or_array_layers: 1,
        };
        let mut image = Image::new(
            size,
            TextureDimension::D2,
            self.pixels.to_vec(),
            format(settings.is_srgb),
            settings.asset_usage,
        );
        image.sampler = settings.sampler.clone();
        let cover = self.cover.as_ref().map(|texels| Cover {
            size: self.size,
            texels: texels.to_vec(),
        });
        (image, cover)
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        HELPERS.with(|helpers| helpers.taken(&self.pixels));
    }
}

/// What a helper does: unpack `file` as the engine's loader would, to
/// `[width, height, pixels, cover]`. Nothing if it isn't a picture of a byte
/// a channel.
#[wasm_bindgen]
pub fn unpack_picture(file: &[u8], kind: &str, srgb: bool, covered: bool) -> Option<Array> {
    let image = Image::from_buffer(
        file,
        ImageType::Extension(kind),
        CompressedImageFormats::NONE,
        srgb,
        ImageSampler::Default,
        RenderAssetUsages::RENDER_WORLD,
    )
    .ok()?;
    if image.texture_descriptor.format != format(srgb) {
        return None;
    }
    let cover = covered.then(|| Cover::of_image(&image)).flatten();
    let cover = cover.map(|cover| Uint8Array::from(&cover.texels[..]));
    Some(Array::of4(
        &image.width().into(),
        &image.height().into(),
        &Uint8Array::from(&image.data?[..]),
        &cover.into(),
    ))
}
