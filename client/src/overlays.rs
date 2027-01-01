//! Sprite layers drawn over the snapshot visuals:
//!
//! - **Team layers**: art in a player's colour is a base image plus a grey
//!   team layer, drawn as a child sprite tinted with the owner's colour. Any
//!   colour works without baking a sprite per colour.
//! - **Silhouettes**: an occluded unit is redrawn with a dark rim, translucent
//!   equipment and team-coloured clothing above the tree, peak or building.
//!
//! Presentation only.

use bevy::prelude::*;
use bevy::sprite::Anchor;
use shared::PlayerId;

use crate::presentation::{CitizenVisual, SimVisual};
use crate::render::pictures::{Cover, Covers};
use crate::render::{layers, team_rgb, ArtAssets};

/// The team layer of a sprite: a child of its root, tinted `tint`.
#[derive(Component)]
pub struct TeamLayer {
    pub tint: Color,
}

/// A citizen's silhouette, a separate sprite drawn above every object.
#[derive(Component)]
pub struct Silhouette {
    pub unit: Entity,
    pub detail: [Option<Entity>; 2],
    pub tint: Color,
}

#[derive(Component)]
pub struct SilhouetteDetail;

/// Points on a citizen's body, relative to its ground point in world px,
/// checked against what stands in front of it: head, chest, middle, sides,
/// knees.
const BODY_POINTS: [Vec2; 6] = [
    Vec2::new(0.0, 50.0),
    Vec2::new(0.0, 36.0),
    Vec2::new(0.0, 22.0),
    Vec2::new(-8.0, 28.0),
    Vec2::new(8.0, 28.0),
    Vec2::new(0.0, 8.0),
];
/// How many of them must be covered for the silhouette to show.
const HIDDEN_POINTS: usize = 2;
/// How far outside the camera's view a unit still gets its silhouette
/// worked out, in world px: more than a unit is tall, so one walking into
/// view already has it.
const VIEW_MARGIN: f32 = 96.0;

/// The tint for an owner's team layer. The layer stores shading divided by
/// 1.3 (so it fits in a texture), which this multiplies back.
pub fn team_tint(owner: Option<PlayerId>) -> Color {
    let [r, g, b] = team_rgb(owner);
    let linear = Color::srgb_u8(r, g, b).to_linear();
    Color::LinearRgba(LinearRgba::new(
        linear.red * 1.3,
        linear.green * 1.3,
        linear.blue * 1.3,
        1.0,
    ))
}

/// Lift value while keeping the team hue saturated beneath the shaded detail.
pub fn silhouette_tint(owner: Option<PlayerId>) -> Color {
    let [r, g, b] = team_rgb(owner);
    let peak = r.max(g).max(b).max(1) as f32;
    let light = |c: u8| c as f32 / peak;
    Color::srgb(light(r), light(g), light(b))
}

/// The team layer sprite for a root sprite: same size and frame.
pub fn team_layer_sprite(root: &Sprite, image: Handle<Image>, tint: Color) -> Sprite {
    Sprite {
        image,
        color: tint,
        custom_size: root.custom_size,
        texture_atlas: root.texture_atlas.clone(),
        ..default()
    }
}

#[allow(clippy::type_complexity)]
/// Keep team layers on their root's frame (citizens animate) and fade
/// (unfinished buildings are drawn translucent).
pub fn sync_team_layers(
    art: Option<Res<ArtAssets>>,
    roots: Query<(&Sprite, &Anchor, Option<&CitizenVisual>), (With<SimVisual>, Without<TeamLayer>)>,
    mut team_layers: Query<(&ChildOf, &TeamLayer, &mut Sprite, &mut Anchor), Without<SimVisual>>,
) {
    for (parent, team, mut sprite, mut anchor) in &mut team_layers {
        let Ok((root, root_anchor, citizen)) = roots.get(parent.parent()) else {
            continue;
        };
        // A citizen's animations each have their own frame size and anchor.
        if sprite.custom_size != root.custom_size {
            sprite.custom_size = root.custom_size;
        }
        if *anchor != *root_anchor {
            *anchor = *root_anchor;
        }
        if let (Some(citizen), Some(art)) = (citizen, art.as_deref()) {
            if let Some(image) = citizen
                .sheet(art)
                .and_then(|sheet| sheet.layers.team.as_ref())
            {
                if sprite.image != *image {
                    sprite.image = image.clone();
                }
            }
        }
        if sprite.texture_atlas != root.texture_atlas {
            sprite.texture_atlas = root.texture_atlas.clone();
        }
        let tint = team.tint.with_alpha(root.color.alpha());
        if sprite.color != tint {
            sprite.color = tint;
        }
    }
}

/// Something that can hide a unit: where its sprite is drawn, and where that
/// is opaque.
struct Blocker<'a> {
    rect: Rect,
    depth: f32,
    cover: &'a Cover,
    /// Sprite size in world px and its anchor's position in the sprite
    /// (-0.5..0.5, y up).
    size: Vec2,
    anchor: Vec2,
    at: Vec2,
    unturn: Quat,
}

impl Blocker<'_> {
    /// Whether the sprite is opaque at world point `p`.
    fn covers(&self, p: Vec2) -> bool {
        if !self.rect.contains(p) {
            return false;
        }
        let mut local = p - self.at;
        if self.unturn != Quat::IDENTITY {
            local = (self.unturn * local.extend(0.)).truncate();
        }
        let n = local / self.size + self.anchor;
        self.cover.hides(Vec2::new(n.x + 0.5, 0.5 - n.y))
    }
}

/// The part of the world the camera shows, grown by `margin` world px.
/// `None` when there is no camera to ask, and then everything counts.
pub(crate) fn camera_view(
    camera: &Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
    margin: f32,
) -> Option<Rect> {
    let (camera, transform) = camera.single().ok()?;
    let size = camera.logical_viewport_size()?;
    let a = camera.viewport_to_world_2d(transform, Vec2::ZERO).ok()?;
    let b = camera.viewport_to_world_2d(transform, size).ok()?;
    Some(Rect::from_corners(a, b).inflate(margin))
}

/// Show a citizen's silhouette, above everything, while a building, tree or
/// peak in front of it hides part of its body.
///
/// Only for what is on screen: a map has thousands of trees and peaks, and
/// a unit somewhere else needs no silhouette this frame.
#[allow(clippy::type_complexity)]
pub fn update_silhouettes(
    mut commands: Commands,
    art: Option<Res<ArtAssets>>,
    covers: Res<Covers>,
    camera: Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
    units: Query<
        (
            &SimVisual,
            &Transform,
            &Sprite,
            &Anchor,
            &CitizenVisual,
            &Visibility,
        ),
        Without<Silhouette>,
    >,
    occluders: Query<
        (&SimVisual, &Transform, &Sprite, &Anchor),
        (Without<CitizenVisual>, Without<Silhouette>),
    >,
    mut silhouettes: Query<(
        Entity,
        &mut Silhouette,
        &mut Transform,
        &mut Sprite,
        &mut Anchor,
        &mut Visibility,
    )>,
    mut details: Query<
        (&mut Sprite, &mut Anchor),
        (
            With<SilhouetteDetail>,
            Without<Silhouette>,
            Without<SimVisual>,
        ),
    >,
) {
    let Some(art) = art else {
        return;
    };
    let view = camera_view(&camera, VIEW_MARGIN);
    let covers = covers.read();
    let blockers: Vec<Blocker> = occluders
        .iter()
        .filter(|(visual, ..)| visual.occludes && visual.revealed)
        .filter_map(|(_, transform, sprite, anchor)| {
            let at = transform.translation;
            let size = sprite.custom_size?;
            // The whole sprite (the click box is trimmed at the sides).
            let min = at.truncate() - (anchor.as_vec() + Vec2::splat(0.5)) * size;
            let mut rect = Rect::from_corners(min, min + size);
            // A tree pivots about its trunk on a blow. Its farthest corner
            // can move at most two diagonals times sin(half the angle).
            if transform.rotation != Quat::IDENTITY {
                rect = rect.inflate(2. * size.length() * transform.rotation.z.abs());
            }
            // Off screen, it hides nothing that is on it.
            if view.is_some_and(|view| view.intersect(rect).is_empty()) {
                return None;
            }
            Some(Blocker {
                rect,
                depth: at.z,
                cover: covers.get(&sprite.image.id())?,
                size,
                anchor: anchor.as_vec(),
                at: at.truncate(),
                unturn: transform.rotation.inverse(),
            })
        })
        .collect();

    for (entity, mut silhouette, mut transform, mut sprite, mut anchor, mut visibility) in
        &mut silhouettes
    {
        let Ok((visual, unit_transform, unit_sprite, unit_anchor, citizen, unit_visibility)) =
            units.get(silhouette.unit)
        else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let at = unit_transform.translation;
        if !visual.revealed
            || *unit_visibility == Visibility::Hidden
            || view.is_some_and(|view| !view.contains(at.truncate()))
        {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        }
        // A unit in view may cross behind a roof on any frame.
        let sheet = citizen.sheet(&art);
        if let Some(image) = sheet.and_then(|sheet| sheet.layers.silhouette.as_ref()) {
            if sprite.image != *image {
                sprite.image = image.clone();
            }
        }
        if sprite.texture_atlas != unit_sprite.texture_atlas {
            sprite.texture_atlas = unit_sprite.texture_atlas.clone();
        }
        if sprite.custom_size != unit_sprite.custom_size {
            sprite.custom_size = unit_sprite.custom_size;
        }
        if *anchor != *unit_anchor {
            *anchor = *unit_anchor;
        }
        let shown = hidden_points(at, &blockers) >= HIDDEN_POINTS;
        visibility.set_if_neq(if shown {
            transform.translation = at.truncate().extend(layers::SILHOUETTE);
            transform.rotation = unit_transform.rotation;
            transform.scale = unit_transform.scale;
            let team = sheet.and_then(|s| s.layers.team.as_ref());
            // Keep skin, trousers and weapons distinct. Only the uniform
            // receives the team tint. The silhouette supplies a cool rim.
            sprite.color = if team.is_some() {
                Color::srgb(0.23, 0.30, 0.40)
            } else {
                silhouette.tint
            };
            // A merchant disappearing under the awning must leave no
            // standing outline or clothing over an intervening tree.
            let alpha = unit_sprite.color.alpha();
            sprite.color.set_alpha(alpha);
            let layers = [
                (
                    Some(&unit_sprite.image),
                    Color::srgba(0.93, 0.96, 1., 0.76 * alpha),
                ),
                (team, silhouette.tint.with_alpha(0.9 * alpha)),
            ];
            for (i, (image, tint)) in layers.into_iter().enumerate() {
                // Allocate detail only on first occlusion. Parenting keeps
                // visibility and lifetime tied to the silhouette.
                if let Some(child) = silhouette.detail[i] {
                    if let Ok((mut detail, mut pivot)) = details.get_mut(child) {
                        if let Some(image) = image {
                            detail.image = image.clone();
                            detail.color = tint;
                            detail.texture_atlas = unit_sprite.texture_atlas.clone();
                            detail.custom_size = unit_sprite.custom_size;
                            *pivot = *unit_anchor;
                        } else {
                            detail.color = Color::NONE;
                        }
                    }
                } else if let Some(image) = image {
                    silhouette.detail[i] = Some(
                        commands
                            .spawn((
                                SilhouetteDetail,
                                team_layer_sprite(unit_sprite, image.clone(), tint),
                                *unit_anchor,
                                Transform::from_xyz(0., 0., 0.001 * (i + 1) as f32),
                                ChildOf(entity),
                            ))
                            .id(),
                    );
                }
            }
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

/// How many of a unit's body points (unit at `at`) something in front of it
/// (a higher z, nearer the camera) covers with opaque pixels.
fn hidden_points(at: Vec3, blockers: &[Blocker]) -> usize {
    let ground = at.truncate();
    let near: Vec<&Blocker> = blockers
        .iter()
        .filter(|b| b.depth > at.z)
        .filter(|b| {
            let body = Rect::from_corners(
                ground + Vec2::new(-10.0, 0.0),
                ground + Vec2::new(10.0, 56.0),
            );
            !b.rect.intersect(body).is_empty()
        })
        .collect();
    BODY_POINTS
        .iter()
        .filter(|&&offset| near.iter().any(|b| b.covers(ground + offset)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_pixels_hide_and_clear_ones_dont() {
        // Two texels a side: only the top left one is opaque.
        let mut pixels = [0; 16];
        pixels[3] = 255;
        let at = Vec2::new(500.0, -300.0);
        let mut blocker = Blocker {
            rect: Rect::from_center_size(at + Vec2::Y * 50.0, Vec2::splat(100.0)),
            depth: 1.0,
            cover: &Cover::of(&pixels, UVec2::splat(2)),
            size: Vec2::splat(100.0),
            anchor: Anchor::BOTTOM_CENTER.as_vec(),
            at,
            unturn: Quat::IDENTITY,
        };
        assert!(blocker.covers(at + Vec2::new(-25.0, 75.0)));
        for clear in [(25.0, 75.0), (-25.0, 25.0), (25.0, 25.0), (-75.0, 75.0)] {
            assert!(!blocker.covers(at + Vec2::from(clear)), "{clear:?}");
        }
        let edge = at + Vec2::new(-1., 75.);
        assert!(blocker.covers(edge));
        blocker.unturn = Quat::from_rotation_z(-0.022);
        assert!(!blocker.covers(edge));
    }

    #[test]
    fn tints_follow_the_owners_colour() {
        let player = Some(PlayerId::PLAYER_1);
        let silhouette = silhouette_tint(player).to_srgba();
        let [r, g, b] = team_rgb(player);
        // Lighter than the team colour, never darker.
        assert!(silhouette.red >= r as f32 / 255.0);
        assert!(silhouette.green >= g as f32 / 255.0);
        assert!(silhouette.blue >= b as f32 / 255.0);
        let red = silhouette_tint(Some(PlayerId(2))).to_srgba();
        assert!(red.red > 0.95 && red.green < 0.5 && red.blue < 0.5);
        assert_ne!(team_tint(player), team_tint(Some(PlayerId(2))));
    }
}
