//! Visible casualties are detached from picking, commands and health bars.
//! The body, team paint and any smoke share a lifetime and a fog check.
use super::{
    destruction, effect_step, layers, locomotion, show_frame, snapshots_advanced, ArtAssets,
    CitizenAnim, CitizenVisual, FogOfWar, GameState, SelectionState, SimSession, TeamLayer,
};
use bevy::ecs::system::NonSend;
use bevy::{prelude::*, sprite::Anchor};
use shared::PlayerId;

#[derive(Component)]
pub(crate) struct Casualty {
    elapsed: f32,
    started: bool,
    owner: Option<PlayerId>,
    grid: Vec2,
    pose: Pose,
    position: Vec3,
    size: Vec2,
    anchor: Anchor,
    colour: Color,
    smoke: Option<Entity>,
}

// In falls.py the optional kneeling entry follows the normal 15 poses.
// Both paths share the roll and final ground pose, 7 through 14.
const FALL: usize = 15;
const ENTRY: usize = 7;

/// A missing clip can borrow another sheet. Read the image on screen,
/// including how far a worker got through lowering or raising a tool.
fn kneeling(kind: shared::UnitType, look: &crate::render::CitizenArt, sprite: &Sprite) -> bool {
    use CitizenAnim::{Attack, DrillKneel, Kneel, Mine, Saw};
    let showing = |clip| look.has(clip) && sprite.image == look.anim(clip).layers.base;
    // A gunner fires from one knee. A citizen fights standing up.
    if (kind != shared::UnitType::Citizen && showing(Attack))
        || showing(Saw)
        || (look.has(DrillKneel) && showing(Mine))
    {
        return true;
    }
    [Kneel, DrillKneel].into_iter().any(|clip| {
        let frames = look.anim(clip).frames;
        showing(clip)
            && sprite
                .texture_atlas
                .as_ref()
                .is_some_and(|a| a.index % frames >= frames / 2)
    })
}

enum Pose {
    Fall {
        sheet: crate::render::SheetAnim,
        row: usize,
        kneeling: bool,
        vehicle: bool,
    },
    Tilt,
    Sink(Option<TextureAtlas>),
}

impl Pose {
    fn wreck(&self) -> bool {
        matches!(self, Self::Tilt | Self::Fall { vehicle: true, .. })
    }
}

impl Casualty {
    /// `None` when its fall can't be drawn yet: it only fades.
    pub(super) fn new(
        actor: &CitizenVisual,
        art: &ArtAssets,
        transform: &Transform,
        sprite: &Sprite,
        anchor: &Anchor,
        owner: Option<PlayerId>,
    ) -> Option<Self> {
        let pose = if actor.afloat() {
            Pose::Sink(sprite.texture_atlas.clone())
        } else if let Some((look, sheet)) = actor
            .looks(art)
            .and_then(|look| look.fall.as_ref().map(|s| (look, s)))
        {
            if sheet.here {
                Pose::Fall {
                    sheet: sheet.clone(),
                    row: locomotion::direction_of(actor.displayed_heading(), sheet.directions),
                    kneeling: sheet.frames == FALL + ENTRY && kneeling(actor.kind, look, sprite),
                    vehicle: actor.vehicle(),
                }
            } else if actor.vehicle() {
                // Keep the living sprite if the wreck is still downloading.
                Pose::Tilt
            } else {
                return None;
            }
        } else {
            Pose::Tilt
        };
        Some(Self {
            elapsed: 0.,
            started: false,
            owner,
            grid: actor.last_grid,
            pose,
            position: transform.translation,
            size: sprite.custom_size.unwrap_or_default(),
            anchor: *anchor,
            colour: sprite.color,
            smoke: None,
        })
    }

    fn duration(&self) -> f32 {
        match self.pose {
            Pose::Fall { vehicle: true, .. } | Pose::Tilt => 5.0,
            Pose::Fall { .. } => 4.2,
            Pose::Sink(_) => 1.65,
        }
    }

    fn draw(
        &self,
        sprite: &mut Sprite,
        anchor: &mut Anchor,
        transform: &mut Transform,
        layouts: &Assets<TextureAtlasLayout>,
    ) -> f32 {
        let t = self.elapsed;
        let mut opacity = ((self.duration() - t) / 0.85).clamp(0., 1.);
        transform.translation = self.position;
        match &self.pose {
            Pose::Fall {
                sheet,
                row,
                kneeling,
                vehicle,
            } => {
                let last = if sheet.frames == FALL + ENTRY {
                    FALL - 1
                } else {
                    sheet.frames - 1
                };
                let step = ((t * sheet.fps) as usize).min(last);
                let frame = if *kneeling && step < ENTRY {
                    FALL + step
                } else {
                    step
                };
                transform.rotation = Quat::IDENTITY;
                transform.scale = Vec3::ONE;
                show_frame(&mut *sprite, anchor, sheet, *row, frame, 0.);
                if *vehicle {
                    // Let the flash clear before the paint burns away.
                    let burn = ((t - 0.12) / 0.42).clamp(0., 1.);
                    sprite.color =
                        Color::srgb(1. - 0.42 * burn, 1. - 0.48 * burn, 1. - 0.53 * burn);
                }
                if step == last {
                    transform.translation.z = layers::GROUND_DECAL + 0.1;
                }
            }
            Pose::Tilt => {
                let hit = (t / 0.42).min(1.);
                transform.rotation = Quat::from_rotation_z(-0.14 * hit);
                transform.translation.y -= 0.06 * self.size.y * hit;
                sprite.color = Color::srgb(1. - 0.56 * hit, 1. - 0.62 * hit, 1. - 0.66 * hit);
            }
            Pose::Sink(atlas) => {
                // List, then disappear behind a rising waterline. Crop the
                // original atlas cell so a neighbouring ship never leaks in.
                let q = (t / self.duration()).min(1.);
                transform.rotation = Quat::from_rotation_z(0.24 * q);
                transform.translation.y -= self.size.y * q * q;
                if let Some(cell) = atlas
                    .as_ref()
                    .and_then(|a| layouts.get(&a.layout)?.textures.get(a.index))
                {
                    let remain = (1. - q * q).max(0.01);
                    let mut rect = cell.as_rect();
                    rect.max.y = rect.min.y + rect.height() * remain;
                    sprite.rect = Some(rect);
                    sprite.texture_atlas = None;
                    sprite.custom_size = Some(self.size * Vec2::new(1., remain));
                    anchor.0.y = 0.5 - (0.5 - self.anchor.0.y) / remain;
                }
                opacity *= 1.0 - 0.45 * q;
            }
        }
        if !self.pose.wreck() {
            sprite.color = self.colour;
        }
        sprite.color.set_alpha(opacity);
        opacity
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn animate(
    mut commands: Commands,
    time: Res<Time>,
    #[cfg(all(not(target_arch = "wasm32"), debug_assertions))] capture: Option<
        Res<crate::dev_capture::DevCapture>,
    >,
    state: Res<State<GameState>>,
    session: NonSend<SimSession>,
    fog: Option<Res<FogOfWar>>,
    selection: Res<SelectionState>,
    layouts: Res<Assets<TextureAtlasLayout>>,
    server: Res<AssetServer>,
    mut damage: ResMut<destruction::DamageArt>,
    mut dying: Query<
        (
            Entity,
            &mut Casualty,
            &mut Sprite,
            &mut Anchor,
            &mut Transform,
            Option<&Children>,
        ),
        Without<crate::arrows::AwaitStone>,
    >,
    mut paint: Query<(&mut Sprite, &mut Anchor, &TeamLayer), Without<Casualty>>,
    mut smoke: Query<&mut Sprite, (Without<Casualty>, Without<TeamLayer>)>,
) {
    let dt = effect_step(state.get(), &session, time.delta_secs());
    let replaced = session.watching() && !snapshots_advanced(&session);
    for (entity, mut death, mut body, mut anchor, mut transform, children) in &mut dying {
        // A body may have waited several frames for a siege stone. Start
        // on the entry pose and hold the last picture on pause.
        if death.started {
            death.elapsed += dt;
        } else {
            death.started = true;
        }
        // Keep each column at a repeatable point in the animation for QA.
        #[cfg(all(not(target_arch = "wasm32"), debug_assertions))]
        if capture
            .as_ref()
            .is_some_and(|cfg| cfg.scene == "losses" && !cfg.sequence)
        {
            let column = death.grid.x - death.grid.y;
            death.elapsed = if column < 0. {
                0.24
            } else if column < 4. {
                0.47
            } else {
                1.45
            };
        }
        if replaced
            || death.elapsed >= death.duration()
            || fog.as_ref().is_some_and(|fog| {
                !fog.shows(
                    selection.active_player,
                    death.owner,
                    death.grid.x,
                    death.grid.y,
                )
            })
        {
            commands.entity(entity).despawn();
            continue;
        }
        let alpha = death.draw(&mut body, &mut anchor, &mut transform, &layouts);
        let t = death.elapsed;
        for child in children.into_iter().flatten() {
            if let Ok((mut layer, mut pivot, team)) = paint.get_mut(*child) {
                if let Pose::Fall { sheet, .. } = &death.pose {
                    if let Some(image) = &sheet.layers.team {
                        layer.image = image.clone();
                    }
                }
                layer.rect = body.rect;
                layer.custom_size = body.custom_size;
                layer.texture_atlas = body.texture_atlas.clone();
                *pivot = *anchor;
                let marking = if death.pose.wreck() {
                    (1. - t * 2.5).max(0.)
                } else {
                    1.
                };
                layer.color = team.tint.with_alpha(alpha * marking);
            }
        }
        if death.pose.wreck() {
            let rect = destruction::frame(
                if t < 1.6 { 1280 } else { 1024 },
                128,
                (t * 19.) as u32 % 32,
            );
            if let Some(plume) = death.smoke {
                if let Ok(mut sprite) = smoke.get_mut(plume) {
                    sprite.rect = Some(rect);
                    sprite.color.set_alpha(alpha);
                }
            } else {
                death.smoke = Some(
                    commands
                        .spawn((
                            Sprite {
                                image: damage.load(&server),
                                rect: Some(rect),
                                custom_size: Some(Vec2::splat(46.)),
                                ..default()
                            },
                            Anchor(Vec2::new(0., -0.33)),
                            Transform::from_xyz(0., 13., 0.0003),
                            ChildOf(entity),
                        ))
                        .id(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casualty(pose: Pose, elapsed: f32) -> Casualty {
        Casualty {
            pose,
            elapsed,
            started: false,
            owner: None,
            grid: Vec2::ZERO,
            position: Vec3::new(2., 3., 12.),
            size: Vec2::splat(40.),
            anchor: Anchor::CENTER,
            colour: Color::WHITE,
            smoke: None,
        }
    }

    fn fall(frames: usize, kneeling: bool) -> Casualty {
        let sheet = crate::render::SheetAnim {
            layers: crate::render::Layered {
                base: default(),
                team: None,
                silhouette: None,
            },
            layout: default(),
            frames,
            fps: 26.,
            size: Vec2::splat(42.),
            anchor: Anchor(Vec2::new(0.1, -0.2)),
            directions: 8,
            stride: None,
            rolling: false,
            here: true,
        };
        casualty(
            Pose::Fall {
                sheet,
                row: 3,
                kneeling,
                vehicle: false,
            },
            0.,
        )
    }

    #[test]
    fn a_low_entry_rejoins_the_standing_fall_without_changing_the_landing_time() {
        let layouts = Assets::default();
        for kneeling in [false, true] {
            let mut body = fall(22, kneeling);
            let mut sprite = Sprite::default();
            let mut pivot = Anchor::CENTER;
            let mut transform = Transform::from_rotation(Quat::from_rotation_z(0.04))
                .with_scale(Vec3::new(1., 0.96, 1.));
            let start = if kneeling { 15 } else { 0 };
            for (step, frame) in (start..start + 7).chain(7..=14).chain([14]).enumerate() {
                body.elapsed = (step as f32 + 0.1) / 26.;
                body.draw(&mut sprite, &mut pivot, &mut transform, &layouts);
                assert_eq!(sprite.texture_atlas.as_ref().unwrap().index, 66 + frame);
                assert_eq!(transform.rotation, Quat::IDENTITY);
                assert_eq!(transform.scale, Vec3::ONE);
                assert_eq!(transform.translation.z < body.position.z, step >= 14);
            }
        }
    }

    #[test]
    fn a_body_keeps_its_direction_and_final_contact_pose_until_the_fade() {
        let mut body = fall(15, false);
        let layouts = Assets::default();
        let mut sprite = Sprite::default();
        let mut pivot = Anchor::CENTER;
        let mut transform = Transform::default();
        for (t, index) in [(0., 45), (0.24, 51), (0.5, 58), (7. / 13., 59), (3., 59)] {
            body.elapsed = t;
            assert_eq!(
                body.draw(&mut sprite, &mut pivot, &mut transform, &layouts),
                1.
            );
            assert_eq!(sprite.texture_atlas.as_ref().unwrap().index, index);
        }
        assert_eq!(pivot.0, Vec2::new(0.1, -0.2));
        assert!(transform.translation.z < body.position.z);
        body.elapsed = body.duration();
        assert_eq!(
            body.draw(&mut sprite, &mut pivot, &mut transform, &layouts),
            0.
        );
    }

    #[test]
    fn a_vehicle_burns_after_the_flash_and_keeps_its_broken_pose_until_fade() {
        let mut wreck = fall(15, false);
        if let Pose::Fall { vehicle, .. } = &mut wreck.pose {
            *vehicle = true;
        }
        assert!(wreck.pose.wreck());
        let mut sprite = Sprite::default();
        let mut pivot = Anchor::CENTER;
        let mut transform = Transform::default();
        for (t, frame) in [(0.08, 2), (0.31, 8), (0.55, 14), (4.5, 14)] {
            wreck.elapsed = t;
            let alpha = wreck.draw(&mut sprite, &mut pivot, &mut transform, &Assets::default());
            assert_eq!(sprite.texture_atlas.as_ref().unwrap().index, 45 + frame);
            assert_eq!(transform.rotation, Quat::IDENTITY);
            assert_eq!(sprite.color.to_srgba().red < 0.99, t > 0.12);
            assert!((alpha - ((5. - t) / 0.85).min(1.)).abs() < 0.001);
        }
    }

    #[test]
    fn sinking_only_crops_the_displayed_atlas_cell_from_below() {
        let mut layouts = Assets::default();
        let layout = layouts.add(TextureAtlasLayout::from_grid(
            UVec2::splat(40),
            4,
            2,
            None,
            None,
        ));
        let mut ship = casualty(Pose::Sink(Some(TextureAtlas { layout, index: 5 })), 0.);
        ship.elapsed = ship.duration() / 2.;
        let mut sprite = Sprite::default();
        let mut pivot = Anchor::CENTER;
        let mut transform = Transform::default();
        ship.draw(&mut sprite, &mut pivot, &mut transform, &layouts);
        assert_eq!(sprite.rect, Some(Rect::new(40., 40., 80., 70.)));
        assert_eq!(sprite.custom_size, Some(Vec2::new(40., 30.)));
        assert_eq!(transform.translation.y, -7.);
    }
}
