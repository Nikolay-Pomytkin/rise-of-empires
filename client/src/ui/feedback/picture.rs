//! One explicit request for Bevy's own render target. No desktop capture,
//! file picker, disk copy or network access. Only the reviewed RGB pixels
//! become an attachment.

use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Capturing, Screenshot, ScreenshotCaptured};
use bevy_egui::egui;
use protocol::feedback::{MAX_SCREENSHOT_BYTES, MAX_SCREENSHOT_HEIGHT, MAX_SCREENSHOT_WIDTH};

pub(super) struct Picture {
    pub(super) encoded: String,
    pub(super) preview: egui::ColorImage,
}

pub(super) struct Capture {
    entity: Entity,
    result: Arc<Mutex<Option<Image>>>,
}

impl Capture {
    pub(super) fn poll(&self) -> Option<Result<Picture, &'static str>> {
        let image = self.result.lock().ok()?.take()?;
        Some(prepare(image))
    }

    pub(super) fn cancel(self, commands: &mut Commands) {
        let id = self.entity;
        commands.queue(move |world: &mut World| {
            if let Ok(entity) = world.get_entity_mut(id) {
                // Once extracted, Bevy inserts Captured on this entity and
                // despawns it itself. Don't invalidate that late GPU callback.
                if !entity.contains::<Capturing>() {
                    entity.despawn();
                }
            }
        });
    }
}

pub(super) fn capture(commands: &mut Commands, window: &Window) -> Result<Capture, &'static str> {
    check_size(window.physical_size())?;
    let result = Arc::new(Mutex::new(None));
    // Each request has its own slot. After cancellation even a delayed
    // response can't attach to a later draft or start encoding.
    let slot = Arc::downgrade(&result);
    let entity = commands
        .spawn(Screenshot::primary_window())
        .observe(move |mut event: On<ScreenshotCaptured>| {
            if let Some(slot) = slot.upgrade() {
                if let Ok(mut slot) = slot.lock() {
                    *slot = Some(std::mem::take(&mut event.image));
                }
            }
        })
        .id();
    Ok(Capture { entity, result })
}

// Bound the full-resolution GPU readback as well as the final attachment.
// Check again at delivery in case the window changed size.
fn check_size(size: UVec2) -> Result<(), &'static str> {
    if size.min_element() == 0 {
        return Err("The game window is not visible.");
    }
    if size.max_element() > 8192 || size.x.saturating_mul(size.y) > 4096 * 2304 {
        return Err("Make the game window smaller to take a screenshot.");
    }
    Ok(())
}

fn prepare(mut image: Image) -> Result<Picture, &'static str> {
    check_size(image.size())?;
    // Bevy's screenshot converter handles native BGRA and browser RGBA.
    // If the surface lacks the sRGB tag, keep its displayed bytes as-is.
    image.texture_descriptor.format = match image.texture_descriptor.format {
        TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb => TextureFormat::Bgra8UnormSrgb,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb => TextureFormat::Rgba8UnormSrgb,
        _ => return Err("This display format does not support screenshots."),
    };
    let mut frame = image
        .try_into_dynamic()
        .map_err(|_| "Could not read the game window.")?;
    // Shrink a busy picture again if needed. At 9/16 even uncompressed
    // RGB (540 by 303) fits with room for PNG framing.
    for step in [16, 12, 9] {
        let width = MAX_SCREENSHOT_WIDTH * step / 16;
        let height = MAX_SCREENSHOT_HEIGHT * step / 16;
        if frame.width() > width || frame.height() > height {
            frame = frame.thumbnail(width, height);
        }
        let rgb = frame.to_rgb8();
        let (w, h) = rgb.dimensions();
        let bytes = png_bytes(w, h, &rgb).map_err(|_| "Could not encode the screenshot.")?;
        if bytes.len() <= MAX_SCREENSHOT_BYTES {
            return Ok(Picture {
                encoded: STANDARD.encode(bytes),
                preview: egui::ColorImage::from_rgb([w as usize, h as usize], &rgb),
            });
        }
    }
    Err("The screenshot is too large to attach.")
}

fn png_bytes(w: u32, h: u32, rgb: &[u8]) -> Result<Vec<u8>, png::EncodingError> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fastest);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgb)?;
    writer.finish()?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::render::render_resource::{Extent3d, TextureDimension};
    use std::io::Cursor;

    #[test]
    fn preview_matches_the_rgb_png_on_both_surface_formats() {
        for (format, pixel) in [
            (TextureFormat::Rgba8Unorm, [200, 100, 10, 0]),
            (TextureFormat::Bgra8UnormSrgb, [10, 100, 200, 20]),
        ] {
            let mut image = Image::default();
            image.texture_descriptor.format = format;
            image.data = Some(pixel.to_vec());
            let picture = prepare(image).unwrap();
            assert_eq!(picture.preview.size, [1, 1]);
            assert_eq!(
                picture.preview.pixels,
                [egui::Color32::from_rgb(200, 100, 10)]
            );
            let bytes = STANDARD.decode(&picture.encoded).unwrap();
            let mut reader = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
            assert!(!reader.info().interlaced);
            let mut pixel = [0; 3];
            let frame = reader.next_frame(&mut pixel).unwrap();
            assert_eq!(frame.color_type, png::ColorType::Rgb);
            assert_eq!(frame.bit_depth, png::BitDepth::Eight);
            assert_eq!(pixel, [200, 100, 10]);
        }
    }

    #[test]
    fn busy_frames_shrink_to_fit_even_after_the_first_resize() {
        let mut seed = 35u32;
        let data = (0..1280 * 720 * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        let image = Image::new(
            Extent3d {
                width: 1280,
                height: 720,
                ..default()
            },
            TextureDimension::D2,
            data,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        let picture = prepare(image).unwrap();
        assert!(STANDARD.decode(picture.encoded).unwrap().len() <= MAX_SCREENSHOT_BYTES);
        let [w, h] = picture.preview.size;
        assert!(w > 0 && w < MAX_SCREENSHOT_WIDTH as usize);
        assert!(h > 0 && h < MAX_SCREENSHOT_HEIGHT as usize);
        assert!((w * 9).abs_diff(h * 16) <= 9);
    }

    #[test]
    fn invalid_sources_fail_before_capture_or_encoding() {
        assert!(check_size(UVec2::new(1920, 0)).is_err());
        assert!(check_size(UVec2::new(3840, 2160)).is_ok());
        assert!(check_size(UVec2::new(7680, 4320)).is_err());
        assert!(prepare(Image::default_uninit()).is_err());
        let mut image = Image::default();
        image.texture_descriptor.format = TextureFormat::Rgba16Float;
        assert!(prepare(image).is_err());
    }

    #[test]
    fn cancelling_before_extraction_removes_the_window_request() {
        use bevy::camera::RenderTarget;
        use bevy::window::WindowRef;

        let mut world = World::new();
        let shot = capture(&mut world.commands(), &Window::default()).unwrap();
        let id = shot.entity;
        world.flush();
        assert!(matches!(
            world.get::<Screenshot>(id).unwrap().0,
            RenderTarget::Window(WindowRef::Primary)
        ));
        shot.cancel(&mut world.commands());
        world.flush();
        assert!(world.get_entity(id).is_err());
    }

    #[test]
    fn cancelling_a_capture_does_not_attach_its_late_result_to_another_draft() {
        let mut world = World::new();
        let window = Window::default();
        let old = capture(&mut world.commands(), &window).unwrap();
        let id = old.entity;
        world.flush();
        world.entity_mut(id).insert(Capturing);
        old.cancel(&mut world.commands());
        let new = capture(&mut world.commands(), &window).unwrap();
        world.flush();
        world.trigger(ScreenshotCaptured {
            entity: id,
            image: Image::default(),
        });
        assert!(new.poll().is_none());
        world.trigger(ScreenshotCaptured {
            entity: new.entity,
            image: Image::default(),
        });
        assert!(new.poll().unwrap().is_ok());
        assert!(new.poll().is_none());
    }
}
