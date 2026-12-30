//! One shared sheet for shots, muzzle fire and impacts. Each transient is one
//! sprite, regardless of the number of sparks, droplets or fragments in it.

use bevy::asset::RenderAssetUsages;
use bevy::image::ImageLoaderSettings;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::{Endpoint, Missile};
use crate::render::layers;

pub(crate) fn atlas(server: &AssetServer) -> Handle<Image> {
    server
        .load_builder()
        .with_settings(|settings: &mut ImageLoaderSettings| {
            settings.asset_usage = RenderAssetUsages::RENDER_WORLD;
        })
        .load("sprites/combat.png")
}

// Layout in tools/art/combat/bake.py. The row at 1200 holds five stills.
fn cell(x: u32, y: u32, size: u32, index: u32) -> Rect {
    let cols = 1920 / size;
    let x = x + index % cols * size;
    let y = y + index / cols * size;
    Rect::new(x as f32, y as f32, (x + size) as f32, (y + size) as f32)
}

pub(crate) fn projectile(image: &Handle<Image>, missile: Missile) -> Sprite {
    let (index, size) = match missile {
        Missile::Arrow => (0, Vec2::new(21., 11.)),
        Missile::Bullet | Missile::Flak => (1, Vec2::new(17., 8.)),
        Missile::Sling => (2, Vec2::splat(4.)),
        Missile::Stone(r) => (2, Vec2::splat(r * 2.35)),
        Missile::Shell { radius, .. } => (3, Vec2::splat(radius * 2.35)),
        Missile::Bomb => (4, Vec2::splat(19.)),
    };
    Sprite {
        image: image.clone(),
        rect: Some(cell(0, 1200, 80, index)),
        custom_size: Some(size),
        ..default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Clip {
    Blast,
    Stone,
    Splash,
    Skip,
    Spark,
    Chip,
    Flash,
    Smoke,
    /// A shell bursting among aircraft.
    Flak,
    /// What a burning aircraft trails.
    Burning,
}

impl Clip {
    pub(super) fn impact(missile: Missile, water: bool) -> (Self, f32) {
        use Missile::*;
        if water {
            return if missile.bursts() {
                (Self::Splash, 92.)
            } else {
                (Self::Skip, 40.)
            };
        }
        match missile {
            Shell { radius, .. } => (Self::Blast, 58. + 10. * radius),
            Bomb => (Self::Blast, 104.),
            Flak => (Self::Flak, 62.),
            Stone(radius) => (Self::Stone, 50. + 7. * radius),
            Bullet => (Self::Spark, 31.),
            Arrow | Sling => (Self::Chip, 30.),
        }
    }

    // Seconds and grid layout. The large animations wrap after 12 frames.
    pub(crate) fn frame(self, age: f32) -> Option<Rect> {
        let (duration, count, x, y, size) = match self {
            Self::Blast => (1.05, 24, 0, 0, 160),
            Self::Stone => (0.86, 24, 0, 320, 160),
            Self::Splash => (0.94, 24, 0, 640, 160),
            Self::Skip => (0.45, 12, 0, 960, 80),
            Self::Spark => (0.29, 12, 960, 960, 80),
            Self::Chip => (0.34, 12, 0, 1040, 80),
            Self::Flash => (0.14, 12, 960, 1040, 80),
            Self::Smoke => (0.68, 24, 0, 1120, 80),
            Self::Flak => (1.5, 24, 0, 1280, 80),
            Self::Burning => (1.7, 24, 0, 1360, 80),
        };
        let index = (age / duration * count as f32) as u32;
        (index < count).then(|| cell(x, y, size, index))
    }

    pub(super) fn layer(self) -> f32 {
        match self {
            Self::Flash => layers::FOG - 0.2,
            _ => layers::FOG - 0.3,
        }
    }

    /// World px a second it goes: the smoke of a fire rises on the wind.
    fn drift(self) -> Option<Vec2> {
        (self == Self::Burning).then_some(Vec2::new(8., 32.))
    }
}

#[derive(Component)]
pub(crate) struct Effect {
    pub(super) site: Endpoint,
    clip: Clip,
    age: f32,
}

impl Effect {
    pub(super) fn advance(
        &mut self,
        dt: f32,
        sprite: &mut Sprite,
        mut place: Mut<Transform>,
    ) -> bool {
        self.age += dt;
        let Some(frame) = self.clip.frame(self.age) else {
            return false;
        };
        if sprite.rect != Some(frame) {
            sprite.rect = Some(frame);
        }
        if let Some(drift) = self.clip.drift() {
            place.translation += (drift * dt).extend(0.);
            // The fire over the smoke it leaves. It also puts those that
            // show the same frame next to each other, to be drawn at once.
            place.translation.z = self.clip.layer() - self.age * 1e-3;
        }
        true
    }

    /// Whether it is one of those there may only be so many of. A burning
    /// aircraft trails some thirty at a time, and must not keep a battle's
    /// from being drawn.
    pub(super) fn counts(&self) -> bool {
        self.clip != Clip::Burning
    }
}

/// World px a side of a puff of fire and smoke before it is scaled.
const PUFF: f32 = 64.;

// Reserve space for the larger impacts during dense musket volleys. This
// counts deferred spawns too. Projectiles themselves are never dropped.
pub(super) struct Budget(pub usize);

impl Budget {
    fn allow(&mut self, clip: Clip) -> bool {
        let max = match clip {
            Clip::Blast | Clip::Splash | Clip::Stone => 192,
            _ => 144,
        };
        if self.0 >= max {
            return false;
        }
        self.0 += 1;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn(
        &mut self,
        commands: &mut Commands,
        image: &Handle<Image>,
        site: Endpoint,
        pos: Vec2,
        clip: Clip,
        size: f32,
        angle: f32,
        flip: bool,
    ) {
        if !self.allow(clip) {
            return;
        }
        let flash = clip == Clip::Flash;
        // Anchors in Bevy measure up from the bottom. The muzzle is a
        // quarter cell from the left. Ground contact is 70% down the cell.
        // Up in the air there is no ground to touch.
        let pivot = match clip {
            Clip::Flash => Vec2::new(-0.25, 0.),
            Clip::Flak | Clip::Burning => Vec2::ZERO,
            _ => Vec2::new(0., -0.2),
        };
        // A burning aircraft trails puffs of every size. With a size of its
        // own each would be a material and a draw of its own, and a new one
        // for every frame of it. Scaled, they are all one picture.
        let burning = clip == Clip::Burning;
        let (size, scale) = if burning {
            let scale = Vec3::new(if flip { -size } else { size }, size, PUFF);
            (PUFF, scale / PUFF)
        } else {
            (size, Vec3::ONE)
        };
        commands.spawn((
            Effect {
                site,
                clip,
                age: 0.,
            },
            Sprite {
                image: image.clone(),
                rect: clip.frame(0.),
                custom_size: Some(Vec2::splat(size)),
                flip_x: flip && !flash && !burning,
                ..default()
            },
            Anchor(pivot),
            Transform::from_translation(pos.extend(clip.layer()))
                .with_rotation(Quat::from_rotation_z(angle))
                .with_scale(scale),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Clip::*;

    #[test]
    fn animated_rects_stay_in_their_own_cells_and_expire() {
        let png = include_bytes!("../../assets/sprites/combat.png");
        assert_eq!(&png[16..20], &1920u32.to_be_bytes());
        assert_eq!(&png[20..24], &1440u32.to_be_bytes());
        let mut frames = std::collections::HashSet::new();
        for clip in [
            Blast, Stone, Splash, Skip, Spark, Chip, Flash, Smoke, Flak, Burning,
        ] {
            let mut last = None;
            for ms in 0..=1700 {
                let Some(rect) = clip.frame(ms as f32 / 1000.) else {
                    break;
                };
                assert!(rect.max.x <= 1920. && rect.max.y <= 1440.);
                // The stills have the row between.
                assert!(rect.max.y <= 1200. || rect.min.y >= 1280.);
                if last != Some(rect) {
                    assert!(frames.insert(rect.min.as_uvec2()));
                    last = Some(rect);
                }
            }
            assert_eq!(clip.frame(1.7), None);
        }
        assert_eq!(frames.len(), 6 * 24 + 4 * 12);
    }

    #[test]
    fn heavy_impacts_have_headroom_even_during_a_volley() {
        let mut budget = Budget(0);
        assert_eq!((0..300).filter(|_| budget.allow(Chip)).count(), 144);
        assert_eq!((0..300).filter(|_| budget.allow(Splash)).count(), 48);
        assert!(!budget.allow(Blast));
    }

    #[test]
    fn land_and_water_use_different_impacts() {
        for (missile, land, sea) in [
            (Missile::Arrow, Chip, Skip),
            (Missile::Sling, Chip, Skip),
            (Missile::Bullet, Spark, Skip),
            (Missile::Stone(6.), Stone, Splash),
            (
                Missile::Shell {
                    radius: 3.,
                    lobbed: false,
                },
                Blast,
                Splash,
            ),
        ] {
            assert_eq!(Clip::impact(missile, false).0, land);
            assert_eq!(Clip::impact(missile, true).0, sea);
        }
    }
}
