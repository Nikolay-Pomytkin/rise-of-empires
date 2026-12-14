//! The map drawn with fewer pixels than the display has
//! (`Settings::render_scale`).
//!
//! The main camera draws straight to the window, and stays as it is for
//! everything that asks it where things are: the pointer, the labels, the
//! minimap. While the display has more pixels to a point than the setting
//! allows, a second camera riding on it ([`MapCamera`]) draws the map into a
//! smaller picture, and the main camera draws only that picture, stretched
//! over the window ([`MapScreen`]), with the interface on top at the
//! display's own sharpness. Nothing changes size on screen: the map only
//! softens. Out of a match there is no map, and no second camera. Left to
//! itself (`RenderScale::Auto`), the cap is [`AutoScale`]'s, which moves it
//! as a match goes and may take it below one pixel to a point.
//!
//! What it saves is the map's own drawing, the heavy part of a frame (the
//! terrain's and water's shaders, and every sprite over them). What it adds
//! is the picture stretched over the window once, so the saving is less
//! than the pixels left out.
//!
//! The scenery setting (`render::scenery`) also draws the map through the
//! picture, at the window's full size when nothing asks for fewer pixels,
//! because that is where its colour grade is drawn: the picture is drawn
//! with [`GradeMaterial`], which grades it while the setting is on and
//! copies it as it is while it is off. Prototype lighting reuses that
//! picture, and asks for one of the window's size when scenery is off.
//! Lighting off asks for nothing of its own.
//!
//! A window's scale factor override can't do this. It changes how many
//! pixels a point is, not how many pixels there are to fill: on the desktop
//! the window itself shrinks to keep its points, and in the browser the
//! canvas does.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{RenderTarget, ScalingMode};
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::window::PrimaryWindow;

use super::lighting::PrototypeLighting;
use super::scenery::{scenery_flag, GradeMaterial};
use super::AutoScale;
use crate::camera::MainCamera;
use crate::game_state::GameState;
use crate::settings::Settings;

/// The layer the map's picture is on, which is all the main camera draws
/// while there is one. Everything else is on the default layer.
const SCREEN_LAYER: usize = 1;

/// The camera that draws the map into the smaller picture.
#[derive(Component)]
pub struct MapCamera;

/// The picture of the map, stretched over the window.
#[derive(Component)]
pub struct MapScreen;

/// An empty picture of `size` pixels for the map camera to draw into. It is
/// never read here, so it keeps no pixels of its own.
fn picture(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.data = None;
    // Nor, when the window is resized, the old one's.
    image.copy_on_resize = false;
    image.sampler = ImageSampler::linear();
    image
}

/// The main camera's view for a window of `view` points: the same area,
/// whatever the picture's own size.
fn map_projection(main: &OrthographicProjection, view: Vec2) -> OrthographicProjection {
    OrthographicProjection {
        scaling_mode: ScalingMode::Fixed {
            width: view.x,
            height: view.y,
        },
        ..main.clone()
    }
}

/// The size of the picture the map is drawn into, if any: `reduced`, the
/// smaller one the map resolution asks for; else, with the scenery setting
/// on or prototype lighting on, one as big as the window (of `physical`
/// pixels), for the grade. A reduced picture is never joined by a second
/// full-size one. Lighting off does not ask for a picture.
fn map_picture(reduced: Option<UVec2>, physical: UVec2, scenery: bool, lit: bool) -> Option<UVec2> {
    reduced.or_else(|| ((scenery || lit) && physical.x > 0 && physical.y > 0).then_some(physical))
}

/// Whether `projection` already shows `view` points at `scale`.
fn shows(projection: &Projection, view: Vec2, scale: f32) -> bool {
    let Projection::Orthographic(ortho) = projection else {
        return false;
    };
    let ScalingMode::Fixed { width, height } = ortho.scaling_mode else {
        return false;
    };
    width == view.x && height == view.y && ortho.scale == scale
}

/// Draw the map into a picture while a match is on a display with more
/// pixels to a point than `Settings::render_scale` allows (a smaller one),
/// or with the scenery setting on, or with prototype lighting on (one the
/// window's size), and straight to the window otherwise (then nothing here
/// exists, and nothing is paid for it). Lighting off does not open one.
#[allow(clippy::too_many_arguments)]
pub fn apply_render_scale(
    mut commands: Commands,
    (settings, auto, lighting): (Res<Settings>, Res<AutoScale>, Res<PrototypeLighting>),
    state: Res<State<GameState>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    (mut meshes, mut grades): (ResMut<Assets<Mesh>>, ResMut<Assets<GradeMaterial>>),
    main: Query<(Entity, &Projection), (With<MainCamera>, Without<MapCamera>)>,
    mut map_camera: Query<(Entity, &RenderTarget, &mut Projection), With<MapCamera>>,
    mut screen: Query<(Entity, &mut Transform, &MeshMaterial2d<GradeMaterial>), With<MapScreen>>,
) {
    let (Ok(window), Ok((main_camera, main_projection))) = (windows.single(), main.single()) else {
        return;
    };
    let Projection::Orthographic(main_ortho) = main_projection else {
        return;
    };
    let physical = UVec2::new(window.physical_width(), window.physical_height());
    let in_match = matches!(state.get(), GameState::InGame | GameState::Paused);
    let reduced = settings
        .render_scale
        .picture_size(physical, window.scale_factor(), auto.cap());
    let lit = *lighting != PrototypeLighting::Off;
    let Some(size) = map_picture(reduced, physical, settings.scenery, lit).filter(|_| in_match)
    else {
        if let Ok((camera, ..)) = map_camera.single() {
            commands.entity(camera).despawn();
            commands.entity(main_camera).remove::<RenderLayers>();
        }
        for (entity, ..) in &screen {
            commands.entity(entity).despawn();
        }
        return;
    };
    let view = Vec2::new(window.width(), window.height());
    // The picture covers what the main camera sees, in world units.
    let covers = view * main_ortho.scale;

    let Ok((_, target, mut projection)) = map_camera.single_mut() else {
        let image = images.add(picture(size));
        commands.spawn((
            MapCamera,
            Camera2d,
            Camera {
                // Before the main camera, which draws its picture.
                order: -1,
                ..default()
            },
            // The map is drawn into the picture. The interface stays on the
            // main camera, which is the one egui's primary context is on.
            RenderTarget::Image(image.clone().into()),
            Msaa::Off,
            Projection::Orthographic(map_projection(main_ortho, view)),
            ChildOf(main_camera),
        ));
        commands.spawn((
            MapScreen,
            Mesh2d(meshes.add(Rectangle::new(1.0, 1.0))),
            MeshMaterial2d(grades.add(GradeMaterial::new(image, scenery_flag(settings.scenery)))),
            Transform::from_scale(covers.extend(1.0)),
            RenderLayers::layer(SCREEN_LAYER),
            ChildOf(main_camera),
        ));
        commands
            .entity(main_camera)
            .insert(RenderLayers::layer(SCREEN_LAYER));
        return;
    };

    if !shows(&projection, view, main_ortho.scale) {
        *projection = Projection::Orthographic(map_projection(main_ortho, view));
    }
    if let RenderTarget::Image(target) = target {
        // Looked at before it is borrowed to change, which alone would have
        // it uploaded again.
        let resized = images
            .get(&target.handle)
            .is_some_and(|image| image.size() != size);
        if resized {
            if let Some(mut image) = images.get_mut(&target.handle) {
                *image = picture(size);
            }
            // A camera looks at its target's size again only when its
            // projection changes (or a frame after the image does).
            projection.set_changed();
            // And a material binds its texture again only when it changes.
            for (_, _, material) in &screen {
                if let Some(grade) = grades.get_mut(&material.0) {
                    let _ = grade.into_inner();
                }
            }
        }
    }
    for (_, mut transform, _) in &mut screen {
        if transform.scale.truncate() != covers {
            transform.scale = covers.extend(1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_camera_sees_what_the_main_camera_sees() {
        let main = OrthographicProjection {
            scale: 1.75,
            ..OrthographicProjection::default_2d()
        };
        let view = Vec2::new(1280.0, 720.0);
        let projection = Projection::Orthographic(map_projection(&main, view));
        assert!(shows(&projection, view, 1.75));
        // A zoom or a resized window needs a new one.
        assert!(!shows(&projection, view, 1.5));
        assert!(!shows(&projection, Vec2::new(1024.0, 720.0), 1.75));
        // The main camera's own projection follows the window by itself,
        // which a picture of another size can't.
        assert!(!shows(&Projection::Orthographic(main), view, 1.75));
    }

    #[test]
    fn scenery_draws_the_map_through_a_picture_the_window_s_size() {
        let window = UVec2::new(1920, 1080);
        let smaller = Some(UVec2::new(1280, 720));
        // A smaller picture is drawn whatever the setting.
        assert_eq!(map_picture(smaller, window, false, false), smaller);
        assert_eq!(map_picture(smaller, window, true, false), smaller);
        assert_eq!(map_picture(smaller, window, false, true), smaller);
        // With none, scenery or lighting asks for one, the window's size.
        // Lighting off asks for nothing, so a sharp ungraded match pays nothing.
        assert_eq!(map_picture(None, window, false, false), None);
        assert_eq!(map_picture(None, window, true, false), Some(window));
        assert_eq!(map_picture(None, window, false, true), Some(window));
        // A minimised window has nothing to draw.
        assert_eq!(map_picture(None, UVec2::new(0, 1080), true, true), None);
    }

    #[test]
    fn the_picture_keeps_no_pixels_of_its_own() {
        let image = picture(UVec2::new(640, 360));
        assert_eq!(image.size(), UVec2::new(640, 360));
        assert!(image.data.is_none() && !image.copy_on_resize);
    }
}
