//! Short-lived, ground-anchored parts of the *next* sprite. The old root
//! retains picking, orders, fog and team colour until the normal redraw.
//! No extra sheets, materials, or per-unit animation state at rest.

use bevy::{ecs::system::SystemParam, prelude::*};
use shared::{BuildingType, Culture, EntityId, EntitySnapshot, EntityType, UnitType};

use super::{
    construction::ease, locomotion, team_tint, ArtAssets, CitizenAnim, CitizenVisual, Scaffold,
    SelectionRing, SimSession, SimVisual, VisualLink, CAMP_ART,
};
use crate::render::{activity::Colours, ArtSprite};

const CITY_SECONDS: f32 = 2.4;

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Camp(EntityId, usize),
    City(&'static str),
}

impl Job {
    fn at(
        session: &SimSession,
        entity: &EntitySnapshot,
        link: &VisualLink,
        variant: Option<&'static str>,
        redraw: bool,
    ) -> Option<Self> {
        if link.owner != entity.owner || link.kind != entity.entity_type || link.stand_in {
            return None;
        }
        match entity.entity_type {
            EntityType::Unit(UnitType::Merchant) if !link.camped => {
                // The reservation is already present en route. The snapshot
                // omits both the assigned side and elapsed deployment ticks.
                let id = entity.merchant?.site;
                let site = session.info.as_ref()?.rare_site(id)?;
                let [x, _, z] = entity.position;
                let side = (0..shared::MERCHANT_SPOTS).find(|&i| {
                    let (a, b) = shared::spot(site.at(), i);
                    shared::distance(x, z, a, b) <= sim::systems::CAMP_REACH
                })?;
                Some(Self::Camp(id, side))
            }
            EntityType::Building(BuildingType::TownCenter)
                if redraw
                    && entity.construction.is_none()
                    && link
                        .building_view
                        .is_some_and(|v| v.revealed && v.construction.is_none()) =>
            {
                Some(Self::City(variant?))
            }
            _ => None,
        }
    }
}

/// One crop of the original base and mask. Disjoint rectangles share
/// their exact edges again once the wall, roof or wing has settled.
#[derive(Clone, Copy)]
struct Piece {
    uv: Rect,
    from: f32,
    to: f32,
    offset: Vec2,
}

impl Piece {
    fn new(uv: [f32; 4], from: f32, to: f32, x: f32, y: f32) -> Self {
        Self {
            uv: Rect::new(uv[0], uv[1], uv[2], uv[3]),
            from,
            to,
            offset: Vec2::new(x, y),
        }
    }
}

fn camp(era: u8) -> [Piece; 6] {
    // Set down the baskets and bundles on opposite sides, raise the
    // uprights and pull the canopy taut. The flag goes up last.
    // The later kiosks put the fruit or table at the left of the
    // shop, the tent packs its baskets along the front.
    let (left, edge, wall, peak) = match era {
        3 => (0.23, 0.55, 0.49, 0.10),
        4.. => (0.22, 0.35, 0.46, 0.08),
        _ => (0.42, 0.72, 0.57, 0.14),
    };
    [
        Piece::new([0., edge, left, 1.], 0.04, 0.25, 6., 5.),
        Piece::new([left, 0.71, 1., 1.], 0.23, 0.44, -6., 4.),
        Piece::new([left, wall, 1., 0.71], 0.39, 0.63, 0., -6.),
        Piece::new([left, peak, 1., wall], 0.56, 0.84, 0., -10.),
        Piece::new([0., peak, left, edge], 0.56, 0.84, 0., -10.),
        Piece::new([0., 0., 1., peak], 0.79, 0.98, 0., -5.),
    ]
}

fn city() -> [Piece; 3] {
    [
        Piece::new([0., 0., 0.35, 1.], 0.05, 0.53, 0., 0.),
        Piece::new([0.54, 0., 1., 1.], 0.21, 0.72, 0., 0.),
        Piece::new([0.35, 0., 0.54, 1.], 0.34, 0.85, 0., 0.),
    ]
}

#[derive(Component)]
struct Part {
    piece: Piece,
    at: Vec2,
    timber: bool,
}

impl Part {
    fn pose(&self, p: f32) -> (Vec2, f32) {
        let amount = ease(p, self.piece.from, self.piece.to);
        let alpha = if self.timber {
            0.67 * amount * (1. - ease(p, 0.55, 1.))
        } else {
            amount
        };
        (self.at + self.piece.offset * (1. - amount), alpha)
    }
}

#[derive(Component)]
struct Project {
    job: Job,
    era: u8,
    start: f64,
    heading: f32,
    finish: Option<(f64, f32)>,
    parts: Vec<Entity>,
    footprint: f32,
    top: f32,
    original_pick: Rect,
    target_pick: Rect,
}

impl Project {
    fn add(
        &mut self,
        commands: &mut Commands,
        link: &VisualLink,
        art: &ArtSprite,
        piece: Piece,
        timber: bool,
    ) {
        let size = art.size * piece.uv.size();
        let at = ((piece.uv.center() - 0.5) * Vec2::new(1., -1.) - art.anchor.0) * art.size;
        let rect = Rect::from_corners(piece.uv.min * art.texels, piece.uv.max * art.texels);
        let layers = [
            (Some(&art.layers.base), Color::WHITE),
            (art.layers.team.as_ref(), team_tint(link.owner)),
        ];
        for (i, (image, tint)) in layers.into_iter().enumerate() {
            let Some(image) = image else { continue };
            let depth = if timber {
                0.0005
            } else {
                0.0001 + i as f32 * 0.00002
            };
            let mut part = commands.spawn((
                Part { piece, at, timber },
                ChildOf(link.root),
                Sprite {
                    image: image.clone(),
                    rect: Some(rect),
                    custom_size: Some(size),
                    color: tint.with_alpha(0.),
                    ..default()
                },
                Transform::from_translation(at.extend(depth)),
            ));
            if i == 1 {
                part.insert(Colours);
            }
            self.parts.push(part.id());
        }
    }

    fn progress(&mut self, now: f64, deployed: bool) -> f32 {
        let elapsed = (now - self.start) as f32;
        match self.job {
            Job::City(_) => elapsed / CITY_SECONDS,
            Job::Camp(..) => {
                let p = elapsed / shared::DEPLOY_SECONDS as f32;
                if !deployed {
                    return p.min(0.97);
                }
                // A late observer can see deployment before the estimated
                // clock catches up. Complete the remaining work briefly.
                let (at, seen) = *self.finish.get_or_insert((now, p));
                seen + (now - at) as f32 / 0.42
            }
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pose {
    pub body: f32,
    pub width: f32,
    pub bar: f32,
    heading: Option<f32>,
}

impl Pose {
    pub(super) fn turn(
        self,
        citizen: &mut CitizenVisual,
        mut sprite: Mut<Sprite>,
        art: &ArtAssets,
    ) {
        let Some(angle) = self.heading.filter(|_| citizen.anim == CitizenAnim::Idle) else {
            return;
        };
        let Some(sheet) = citizen.sheet(art) else {
            return;
        };
        let Some(atlas) = &sprite.texture_atlas else {
            return;
        };
        citizen.heading = angle;
        // The frame has already advanced. Only turn the merchant in place.
        super::face_sheet(citizen, sheet.directions, 0., false);
        let index = crate::render::atlas_index(
            citizen.direction,
            atlas.index,
            sheet.frames,
            sheet.directions,
        );
        if atlas.index != index {
            sprite.texture_atlas.as_mut().unwrap().index = index;
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Staging<'w, 's> {
    projects: Query<'w, 's, &'static mut Project>,
    parts: Query<
        'w,
        's,
        (&'static Part, &'static mut Sprite, &'static mut Transform),
        (
            Without<SimVisual>,
            Without<Scaffold>,
            Without<SelectionRing>,
        ),
    >,
    pub fields: Query<'w, 's, &'static crate::crops::FarmCrops>,
    pub(super) images: Res<'w, Assets<Image>>,
    server: Option<Res<'w, AssetServer>>,
}

impl Staging<'_, '_> {
    pub(super) fn active(&self, root: Entity) -> bool {
        self.projects.contains(root)
    }

    /// Retire before a cancellation, a casualty or a change of job.
    pub(super) fn clear(&mut self, commands: &mut Commands, root: Entity) {
        if let Ok(mut project) = self.projects.get_mut(root) {
            for part in project.parts.drain(..) {
                commands.entity(part).despawn();
            }
            commands.entity(root).remove::<Project>();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(
        &mut self,
        commands: &mut Commands,
        session: &SimSession,
        art: &ArtAssets,
        entity: &EntitySnapshot,
        link: &VisualLink,
        variant: Option<&'static str>,
        redraw: bool,
        revealed: bool,
        culture: Culture,
        era: u8,
        mut visual: Mut<SimVisual>,
        heading: f32,
    ) -> Option<Pose> {
        let tick = session.tick();
        let before = session.previous.as_ref().map_or(tick, |s| s.tick);
        let job = (revealed && before < tick)
            .then(|| Job::at(session, entity, link, variant, redraw))
            .flatten();
        let original_pick = self
            .projects
            .get(link.root)
            .map_or(visual.pick, |old| old.original_pick);
        let Some(job) = job else {
            self.clear(commands, link.root);
            if visual.pick != original_pick {
                visual.pick = original_pick;
            }
            return None;
        };
        let now = (before as f64 + (tick - before) as f64 * f64::from(session.alpha.clamp(0., 1.)))
            / f64::from(session.tick_rate.max(1));
        let deployed = super::camped(entity);
        let name = match job {
            Job::Camp(..) => CAMP_ART,
            Job::City(name) => name,
        };
        // Finish the parts already on the ground across an age advance.
        // The normal redraw will use the new era's completed sprite.
        if self
            .projects
            .get(link.root)
            .ok()
            .is_none_or(|old| old.job != job || now < old.start)
        {
            self.clear(commands, link.root);
            if matches!(job, Job::Camp(..)) && !deployed {
                // Crossing someone else's reserved spot is not an arrival.
                let position = Vec2::new(entity.position[0], entity.position[2]);
                let last = super::grid_of(session.previous.as_ref()?, entity.id)?;
                if last.distance(position) > locomotion::JITTER_TILES {
                    return None;
                }
            }
            let look = art.cultured_sprite(name, culture, era)?;
            let initial = Pose {
                body: 1.,
                width: link.footprint,
                bar: link.bar_height,
                heading: None,
            };
            let target_pick = look
                .pick
                .unwrap_or_else(|| super::sprite_pick_rect(look.size, look.anchor));
            if !look.ready(&self.images, self.server.as_deref()) {
                // Leave the last good picture up while its replacement loads.
                return Some(initial);
            }
            if redraw {
                visual.pick = target_pick;
            }
            let mut project = Project {
                original_pick,
                target_pick,
                job,
                era,
                start: now,
                heading,
                finish: deployed.then_some((now, 0.)),
                parts: Vec::with_capacity(12),
                footprint: look.footprint,
                top: look.top() + 6.,
            };
            match job {
                Job::Camp(..) => {
                    for piece in camp(era) {
                        project.add(commands, link, look, piece, false);
                    }
                }
                Job::City(_) => {
                    for piece in city() {
                        project.add(commands, link, look, piece, false);
                    }
                    // Reuse a resident frame. An upgrade alone should never
                    // start a worksite download or hold up a late join.
                    if let Some(frame) = art
                        .scaffold(5, 1, false)
                        .filter(|s| self.images.contains(s.layers.base.id()))
                    {
                        for (left, right) in [(0., 0.21), (0.68, 1.)] {
                            project.add(
                                commands,
                                link,
                                frame,
                                Piece::new([left, 0., right, 1.], 0., 0.23, 0., -5.),
                                true,
                            );
                        }
                    }
                }
            }
            commands.entity(link.root).insert(project);
            return Some(initial);
        }
        let mut project = self.projects.get_mut(link.root).ok()?;
        let p = project.progress(now, deployed);
        // Picking changes at the authoritative swap, even when a late
        // observer is still watching the last equipment settle.
        if redraw && visual.pick != project.target_pick {
            visual.pick = project.target_pick;
        }
        if p >= 1.
            && (project.era == era
                || art
                    .cultured_sprite(name, culture, era)
                    .is_some_and(|look| look.ready(&self.images, self.server.as_deref())))
        {
            return None; // Normal redraw retires the entire old hierarchy.
        }
        for &part in &project.parts {
            if let Ok((part, mut sprite, mut transform)) = self.parts.get_mut(part) {
                let (at, alpha) = part.pose(p);
                if sprite.color.alpha() != alpha {
                    sprite.color.set_alpha(alpha);
                }
                if transform.translation.truncate() != at {
                    transform.translation = at.extend(transform.translation.z);
                }
            }
        }
        let (body, heading) = match job {
            Job::City(_) => (1. - ease(p, 0.63, 0.98), None),
            Job::Camp(..) => {
                // Use the laden trader's own eight standing headings. Turn
                // to each stack in order, then face the awning.
                let left = locomotion::heading_from_index(4, 8);
                let first = project.heading
                    + locomotion::angle_delta(project.heading, left) * ease(p, 0., 0.11);
                let turn =
                    std::f32::consts::FRAC_PI_4 * (2. * ease(p, 0.20, 0.31) - ease(p, 0.45, 0.55));
                (1. - ease(p, 0.49, 0.76), Some(first + turn))
            }
        };
        let t = ease(p, 0.2, 0.95);
        Some(Pose {
            body,
            heading,
            width: link.footprint.lerp(project.footprint, t),
            bar: link.bar_height.lerp(project.top, t),
        })
    }
}

#[cfg(test)]
mod tests;
