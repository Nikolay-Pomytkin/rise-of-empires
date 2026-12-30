//! Warning rings belong to the order, even over unexplored ground. Nothing
//! at the target is queried. Only the owner sees the missile leaving home.

use super::{palette, Notice};
use crate::fog::FogOfWar;
use crate::input::{missile_tile, InputState, MissileAim};
use crate::iso::{grid_to_screen, TILE_H};
use crate::render::{ArtAssets, ArtSprite};
use crate::session::SimSession;
use bevy::prelude::{Assets, Camera, GlobalTransform, Image, Query, With};
use bevy_egui::egui::{self, pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Shape, Stroke};
use bevy_egui::{EguiContexts, EguiTextureHandle};
use shared::{EntitySnapshot, BLAST_RADIUS, WARNING_SECONDS};

const FIRE: Color32 = Color32::from_rgb(255, 106, 62);
const LIGHT: Color32 = Color32::from_rgb(255, 225, 152);

/// The launch limit appears for everyone as the first empire reaches the
/// Modern Age. It stays up between shots and comes back on a saved match.
pub(super) fn notice(session: &SimSession, aim: Option<MissileAim>) -> Option<Notice> {
    let world = session.current.as_ref()?;
    let left = world.launches_left();
    let flights = &world.missiles.strikes;
    let remaining = |tick: u64| {
        tick.saturating_sub(world.tick)
            .div_ceil(u64::from(session.tick_rate.max(1)))
    };
    let (text, colour) = if world.drawn() {
        (
            "Draw · The last missile struck".into(),
            palette::GOLD_BRIGHT,
        )
    } else if left == 0 {
        (
            format!(
                "FINAL LAUNCH   ·   0 left   ·   Match ends in {} s",
                remaining(flights.last()?.impact)
            ),
            FIRE,
        )
    } else if let Some(next) = flights.iter().find(|s| s.impact > world.tick) {
        (
            format!(
                "NUCLEAR STRIKE   ·   Impact in {} s   ·   {left} shared launches left",
                remaining(next.impact)
            ),
            FIRE,
        )
    } else if !flights.is_empty() {
        (
            format!("Missile impact   ·   {left} shared launches left"),
            LIGHT,
        )
    } else if let Some(aim) = aim {
        let action = if aim.target.is_none() {
            "Click explored ground"
        } else if aim.final_shot {
            "Confirm End match to end in a draw"
        } else {
            "Confirm Launch at the silo"
        };
        (
            format!("{action}   ·   Friendly fire   ·   Esc to cancel"),
            LIGHT,
        )
    } else if world.missiles.fired > 0
        || session.info.as_ref().is_some_and(|info| {
            world
                .players
                .iter()
                .any(|p| info.tech_tree().age_reached(&p.current_age.0, "modern_age"))
        })
    {
        if left == 1 {
            (
                "1 nuclear launch left   ·   The next strike ends the match in a draw".into(),
                FIRE,
            )
        } else {
            let ready = world.missiles.silos.iter().any(|s| {
                s.owner == session.player
                    && matches!(s.state, shared::SiloState::Preparing { ready_at } if ready_at <= world.tick)
            });
            let extra = if session.peace_ticks_left() > 0 {
                "   ·   Launches locked during peace"
            } else if ready {
                "   ·   Missile ready"
            } else {
                ""
            };
            (
                format!("Nuclear launches left   ·   {left} shared by all empires{extra}"),
                palette::GOLD_BRIGHT,
            )
        }
    } else {
        return None;
    };
    Some(Notice {
        text,
        colour,
        left: 1.,
    })
}

// The same camera and model produce the seated rocket, socket and detached
// rocket. These extra layers are only requested with the Modern looks.
const PAD: &str = "missile_silo_empty_modern";
const ROCKET: &str = "missile_rocket_modern";
const LINGER: f32 = 3.;

fn fired_here(shot: &shared::Strike, viewer: shared::PlayerId, silo: &EntitySnapshot) -> bool {
    shot.owner == viewer && shot.silo == silo.id && silo.owner == Some(viewer)
}

/// Only a confirmed launch changes the owner's lot. Never consult the
/// preparation clock or change an enemy's silhouette, including in fog.
pub(crate) fn launch_pad(
    session: &SimSession,
    silo: &EntitySnapshot,
    art: Option<&ArtAssets>,
    revealed: bool,
    images: &Assets<Image>,
) -> Option<&'static str> {
    let world = session.current.as_ref()?;
    if !revealed
        || !world
            .missiles
            .strikes
            .iter()
            .any(|shot| fired_here(shot, session.player, silo))
    {
        return None;
    }
    launch_art(art?, images)?;
    Some(PAD)
}

fn launch_art<'a>(art: &'a ArtAssets, images: &Assets<Image>) -> Option<&'a ArtSprite> {
    let pad = art.sprite(PAD)?;
    let rocket = art.sprite(ROCKET)?;
    (pad.ready(images, None) && rocket.ready(images, None)).then_some(rocket)
}

/// Only the terminal tick needs a clock of its own. Live flights and other
/// impacts stay on the simulation timeline, including seeks and pauses.
#[derive(Clone, Copy, Default)]
pub(super) struct Afterglow(f32);

impl Afterglow {
    pub(super) fn waiting(self, session: &SimSession) -> bool {
        self.0 < LINGER
            && session.current.as_ref().is_some_and(|world| {
                world.missiles.final_impact(world.players.len()) == Some(world.tick)
            })
    }

    pub(super) fn advance(&mut self, session: &SimSession, dt: f32) {
        if !self.waiting(session) {
            return;
        }
        let mut speed = 1.;
        if let Some(playback) = &session.watching {
            if playback.paused || playback.broken.is_some() || playback.jump_to.is_some() {
                return;
            }
            speed = crate::replay::SPEEDS
                .get(playback.speed)
                .copied()
                .unwrap_or(1.);
        }
        self.0 = (self.0 + dt * speed).min(LINGER);
    }

    pub(super) fn skip(&mut self) {
        self.0 = LINGER;
    }
}

/// Don't hold back the results for an explosion outside the player's view.
pub(super) fn watch_blast(
    ctx: &egui::Context,
    session: &SimSession,
    camera: &Query<(&Camera, &GlobalTransform), With<crate::camera::MainCamera>>,
) -> bool {
    let Some(view) = crate::overlays::camera_view(camera, 0.) else {
        return false;
    };
    let Some(world) = &session.current else {
        return false;
    };
    if !world.missiles.strikes.iter().any(|shot| {
        let (x, z) = shot.target;
        shot.impact == world.tick && view.contains(grid_to_screen(x as f32, z as f32))
    }) {
        return false;
    }
    let skip = egui::Area::new(egui::Id::new("final_blast"))
        .anchor(
            Align2::CENTER_TOP,
            vec2(0., crate::ui::top_bar::below_center(ctx) + 6.),
        )
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let r = ui.allocate_space(vec2(170., 36.)).1;
            crate::ui::play_menu::frame::action_button(ui, r, "Show results", None, false, true)
        })
        .inner;
    !skip && !ctx.input(|i| i.key_pressed(egui::Key::Enter))
}

/// Simulation time to impact, evaluated in tick differences so a very
/// long match has just as much sub-tick precision as the first minute.
fn seconds_left(session: &SimSession, impact: u64) -> f32 {
    let now = session.tick();
    let span = session
        .previous
        .as_ref()
        .map_or(0, |s| now.saturating_sub(s.tick));
    let left = (impact.saturating_sub(now) as f32
        + span as f32 * (1. - session.alpha.clamp(0., 1.)))
        / session.tick_rate.max(1) as f32;
    left.min(WARNING_SECONDS as f32)
}

pub(super) struct Rocket {
    rect: egui::Rect,
    base: egui::TextureId,
    team: Option<egui::TextureId>,
}

impl Rocket {
    pub(super) fn load(
        contexts: &mut EguiContexts,
        session: &SimSession,
        art: Option<&ArtAssets>,
        images: &Assets<Image>,
    ) -> Option<Self> {
        if session.current.as_ref()?.missiles.strikes.is_empty() {
            return None;
        }
        let sprite = launch_art(art?, images)?;
        let rect = egui::Rect::from_min_size(
            vec2(-(sprite.anchor.0.x + 0.5) * sprite.size.x, -sprite.top()).to_pos2(),
            vec2(sprite.size.x, sprite.size.y),
        );
        let mut layer =
            |h: &bevy::prelude::Handle<Image>| contexts.add_image(EguiTextureHandle::Weak(h.id()));
        Some(Self {
            rect,
            base: layer(&sprite.layers.base),
            team: sprite.layers.team.as_ref().map(layer),
        })
    }

    /// Offset the very same anchored sprite, at the same scale as its lot.
    /// Leave the map at speed. Fade the tip when fully aloft on a tall view.
    fn lift(&self, painter: &Painter, origin: Pos2, zoom: f32, age: f32, owner: shared::PlayerId) {
        let mut rect = egui::Rect::from_min_size(
            origin + self.rect.min.to_vec2() * zoom,
            self.rect.size() * zoom,
        );
        let start = rect.center_bottom();
        rect = rect.translate(-vec2(0., ascent(age) * rect.height()));
        let fade = ((2. - age) * 4.).clamp(0., 1.);
        let nozzle = rect.center_bottom() - vec2(0., rect.height() * 0.05);
        let ignition = (age * 7.).min(1.);
        let width = rect.width();
        let mut exhaust = egui::Mesh::default();
        for i in 0..16 {
            let t = i as f32 / 15.;
            let p = start.lerp(nozzle, t);
            let size = width * (0.35 + (1. - t) * 0.65 + age * 0.5);
            let drift = (age * 4. + i as f32 * 2.4).sin() * size * 0.27;
            puff(
                &mut exhaust,
                p + vec2(drift, 0.),
                vec2(size, size),
                Color32::from_rgb(199, 181, 154).gamma_multiply(fade * ignition * (0.45 - t * 0.2)),
            );
        }
        let heat = fade * ignition;
        puff(
            &mut exhaust,
            nozzle,
            vec2(1.2, 1.6) * width,
            FIRE.gamma_multiply(heat),
        );
        puff(
            &mut exhaust,
            nozzle + vec2(0., width * 0.45),
            vec2(0.54, 1.3) * width,
            LIGHT.gamma_multiply(heat),
        );
        puff(
            &mut exhaust,
            nozzle,
            vec2(0.35, 0.6) * width,
            Color32::WHITE.gamma_multiply(heat),
        );
        painter.add(Shape::mesh(exhaust));
        let uv = egui::Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
        painter.image(self.base, rect, uv, Color32::WHITE.gamma_multiply(fade));
        if let Some(team) = self.team {
            let [r, g, b] = crate::render::team_rgb(Some(owner));
            let tint = Color32::from_rgb(r, g, b).gamma_multiply(fade);
            painter.image(team, rect, uv, tint);
        }
    }
}

fn ascent(age: f32) -> f32 {
    age * (0.35 + 2.75 * age)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    ctx: &egui::Context,
    session: &SimSession,
    input: &InputState,
    (camera, transform): (&Camera, &GlobalTransform),
    scale: f32,
    fog: Option<&FogOfWar>,
    rocket: Option<Rocket>,
    blast: Afterglow,
) {
    let Some(world) = &session.current else {
        return;
    };
    if input.missile.is_none() && world.missiles.strikes.is_empty() {
        return;
    }
    let painter = ctx.layer_painter(egui::LayerId::background());
    let project = |x, z| {
        let point = camera
            .world_to_viewport(transform, grid_to_screen(x, z).extend(0.))
            .ok()?
            / scale.max(0.1);
        Some(pos2(point.x, point.y))
    };
    // The projected circle's axes follow the two diagonals of the grid.
    let Some(origin) = project(0., 0.) else {
        return;
    };
    let half = BLAST_RADIUS * std::f32::consts::FRAC_1_SQRT_2;
    let Some(edge) = project(half, 0.) else {
        return;
    };
    let radius = (edge - origin).abs() * 2.;
    let zoom = radius.y / (half * TILE_H);
    let center = |(x, z): (i32, i32)| project(x as f32, z as f32);
    if let Some(aim) = input.missile {
        let over = input
            .mouse_grid
            .filter(|_| !crate::ui::ui_wants_pointer(ctx));
        let preview = over.and_then(|g| missile_tile(g, fog));
        if let Some(at) = aim.target.or(preview).and_then(center) {
            ring(
                &painter,
                at,
                radius,
                LIGHT,
                if aim.target.is_some() {
                    "Marked"
                } else {
                    "Target"
                },
            );
        } else if let Some(at) = over.and_then(|g| project(g.x, g.y)) {
            ring(&painter, at, radius, palette::PARCHMENT_DIM, "Unexplored");
        }
    }
    let rate = session.tick_rate.max(1) as f32;
    for shot in &world.missiles.strikes {
        let Some(at) = center(shot.target) else {
            continue;
        };
        if shot.impact > world.tick {
            let left = seconds_left(session, shot.impact);
            let age = WARNING_SECONDS as f32 - left;
            let countdown = (shot.impact - world.tick).div_ceil(session.tick_rate.max(1).into());
            let label = format!("Impact in {countdown} s");
            ring(&painter, at, radius, FIRE, &label);
            let pulse = left.fract();
            painter.add(Shape::ellipse_stroke(
                at,
                radius * (0.72 + pulse * 0.28),
                (2., FIRE.gamma_multiply(1. - pulse)),
            ));
            if let Some(rocket) = rocket
                .as_ref()
                .filter(|_| age < 2. && shot.owner == session.player)
            {
                if let Some(base) = world
                    .entities
                    .iter()
                    .find(|e| fired_here(shot, session.player, e))
                    .and_then(|e| project(e.position[0], e.position[2]))
                {
                    rocket.lift(&painter, base, zoom, age, shot.owner);
                }
            }
            if left <= 2. {
                reentry(&painter, at - vec2(0., left * 210.));
            }
        } else {
            impact(
                &painter,
                at,
                radius,
                (world.tick - shot.impact) as f32 / rate + blast.0,
            );
        }
    }
}

fn ring(p: &Painter, at: Pos2, radius: egui::Vec2, ink: Color32, title: &str) {
    p.add(Shape::ellipse_filled(at, radius, ink.gamma_multiply(0.105)));
    p.add(Shape::ellipse_stroke(
        at,
        radius,
        (4., Color32::from_black_alpha(175)),
    ));
    p.add(Shape::ellipse_stroke(at, radius, (2., ink)));
    for sign in [-1., 1.] {
        for axis in [vec2(1., 0.), vec2(0., 1.)] {
            p.line_segment(
                [at + axis * (sign * 5.), at + axis * (sign * 18.)],
                (2., ink),
            );
        }
    }
    let text = p.layout_no_wrap(title.to_owned(), FontId::proportional(14.), ink);
    let rect = Align2::CENTER_BOTTOM.anchor_size(at - vec2(0., 22.), text.size() + vec2(18., 8.));
    p.rect_filled(rect, 4., palette::HUD);
    p.galley(rect.min + vec2(9., 4.), text, ink);
}

fn reentry(p: &Painter, at: Pos2) {
    let up = vec2(0., -1.);
    for i in 1..=12 {
        let t = i as f32 / 12.;
        p.circle_filled(
            at + up * (20. + 72. * t),
            3. + 6. * t,
            FIRE.gamma_multiply((1. - t) * 0.55),
        );
    }
    p.line_segment([at + up * 10., at + up * 32.], (4., LIGHT));
    p.add(Shape::convex_polygon(
        vec![
            at,
            at + up * 19. - vec2(5., 0.),
            at + up * 16. + vec2(5., 0.),
        ],
        Color32::WHITE,
        Stroke::new(1.5, palette::INK_DEEP),
    ));
}

/// A soft particle with the fog, fire and light all batched in one mesh.
fn puff(mesh: &mut egui::Mesh, center: Pos2, radius: egui::Vec2, color: Color32) {
    const SIDES: u32 = 16;
    let first = mesh.vertices.len() as u32;
    mesh.colored_vertex(center, color);
    for i in 0..SIDES {
        let angle = std::f32::consts::TAU * i as f32 / SIDES as f32;
        let rim = vec2(radius.x * angle.cos(), radius.y * angle.sin());
        mesh.colored_vertex(center + rim, Color32::TRANSPARENT);
    }
    for i in 0..SIDES {
        mesh.add_triangle(first, first + 1 + i, first + 1 + (i + 1) % SIDES);
    }
}

fn impact(p: &Painter, at: Pos2, radius: egui::Vec2, age: f32) {
    if age >= LINGER {
        return;
    }
    // The shock front runs along the ground. A column of hot air rises
    // through the dust as the upper cloud expands and cools at the rim.
    let front = (age * 1.3 + 0.08).min(1.);
    let fade = (1. - age / LINGER).max(0.);
    let heat = (1. - age * 0.72).max(0.);
    let size = radius.y;
    let mut clouds = egui::Mesh::default();
    let smoke = Color32::from_rgb(59, 44, 47);
    let ember = Color32::from_rgb(255, 94, 13);
    let gold = Color32::from_rgb(255, 189, 52);
    let glow = at - vec2(0., age * 0.17 * size);
    puff(&mut clouds, at, radius * front, ember.gamma_multiply(fade));
    // Dust settles where the wave passes.
    let rim = clouds.vertices.len() as u32;
    for i in 0..96 {
        let a = std::f32::consts::TAU * (i as f32 / 96.);
        let along = vec2(a.cos() * radius.x, a.sin() * size) * front;
        let h = (i * 19 % 31) as f32 / 31.;
        clouds.colored_vertex(at + along * (0.67 + 0.12 * h), Color32::TRANSPARENT);
        clouds.colored_vertex(at + along * 0.96, LIGHT.gamma_multiply(heat * 0.85));
        clouds.colored_vertex(at + along * 1.01, Color32::TRANSPARENT);
        let left = rim + 3 * i;
        let right = rim + 3 * ((i + 1) % 96);
        for k in 0..2 {
            clouds.add_triangle(left + k, right + k, right + k + 1);
            clouds.add_triangle(left + k, right + k + 1, left + k + 1);
        }
    }
    for i in 0..26 {
        let a = i as f32 * 2.4;
        let h = (i * 19 % 31) as f32 / 31.;
        let along = vec2(a.cos() * radius.x, a.sin() * size);
        let w = size * front * (0.21 + 0.13 * h);
        let dust = at + along * (front * (0.48 + h * 0.39)) - vec2(0., w * age * 0.28);
        puff(
            &mut clouds,
            dust,
            vec2(w, w * 0.56),
            Color32::from_rgb(176, 129, 86).gamma_multiply(fade * 0.52),
        );
    }
    let rise = 1. - (1. - age).max(0.).powi(2);
    let cap = at - vec2(0., size * (rise * 0.74 + 0.24 * age));
    let spread = size * (0.1 + rise * 0.55 + age * 0.08);
    for i in 0..12 {
        let t = i as f32 / 12.;
        let w = spread * (0.35 + 1.6 * (t - 0.48).abs());
        let c = at + (cap - at) * t + vec2((i as f32 * 2.4).sin() * w * 0.13, 0.);
        puff(&mut clouds, c, vec2(w, w), smoke.gamma_multiply(fade));
        puff(&mut clouds, c, vec2(w * 0.8, w), ember.gamma_multiply(heat));
        puff(
            &mut clouds,
            c,
            vec2(w * 0.42, w * 0.8),
            LIGHT.gamma_multiply(heat),
        );
    }
    // Slightly different-sized billows keep the outline broken. Paint the
    // far side first so the inside of the cloud catches the flash below.
    for i in 0..34 {
        let a = i as f32 * 2.4;
        let span = ((i * 13 % 34) as f32 / 34.).sqrt();
        let u = a.cos() * span;
        let v = a.sin() * span;
        let center = cap + vec2(u, v * 0.35 + u * u * 0.19) * spread;
        let w = spread * (0.35 + 0.27 * (i * 7 % 17) as f32 / 17.);
        let r = vec2(w, w * 0.85);
        puff(&mut clouds, center, r, smoke.gamma_multiply(fade));
        let hot = center + vec2(-0.17 * u, 0.19) * w;
        puff(
            &mut clouds,
            hot,
            r * 0.92,
            ember.gamma_multiply((heat * 1.6).min(1.)),
        );
        puff(
            &mut clouds,
            hot,
            r * 0.63,
            gold.gamma_multiply((heat * 1.35).min(1.)),
        );
        puff(&mut clouds, hot, r * 0.33, LIGHT.gamma_multiply(heat));
    }
    let flash = cap + vec2(0., spread * 0.16);
    puff(
        &mut clouds,
        flash,
        vec2(1., 0.55) * spread,
        gold.gamma_multiply(heat),
    );
    puff(
        &mut clouds,
        flash,
        vec2(0.63, 0.45) * spread,
        Color32::WHITE.gamma_multiply(heat),
    );
    puff(
        &mut clouds,
        at,
        vec2(0.83, 0.29) * size,
        LIGHT.gamma_multiply(heat),
    );
    p.add(Shape::mesh(clouds));
    for i in 0..24 {
        let a = i as f32 * 2.4;
        let v = vec2(a.cos(), a.sin() * 0.58);
        let travel = size * front * (0.52 + (i * 7 % 13) as f32 * 0.085);
        let tip = glow + v * travel - vec2(0., heat * age * size);
        p.line_segment(
            [tip - v * (travel * heat * 0.26), tip],
            (1.8, LIGHT.gamma_multiply(heat)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dev_capture::scene_player;
    use shared::{EntityId, PlayerId, Silo, SiloState, Strike, WorldSnapshot};

    fn strike(impact: u64) -> Strike {
        Strike {
            silo: EntityId(11),
            owner: PlayerId(1),
            target: (4, 8),
            impact,
        }
    }

    #[test]
    fn a_confirmed_launch_moves_only_the_owners_own_rocket() {
        let shot = strike(800);
        let rival = PlayerId(2);
        let mut silo = crate::dev_capture::scene_piece(
            shot.silo,
            shot.owner,
            shared::EntityType::Building(shared::BuildingType::MissileSilo),
            0.,
            0.,
        );
        assert!(fired_here(&shot, shot.owner, &silo));
        assert!(!fired_here(&shot, rival, &silo));
        silo.id = EntityId(12);
        assert!(!fired_here(&shot, shot.owner, &silo));
        silo.id = shot.silo;
        silo.owner = Some(rival);
        assert!(!fired_here(&shot, shot.owner, &silo));
        assert!(!fired_here(&shot, rival, &silo));
    }

    #[test]
    fn flight_moves_between_ticks_without_leading_the_launch_or_rewinding_on_a_keyframe() {
        let first = 1_u64 << 38;
        let impact = first + 20 * WARNING_SECONDS;
        let mut session = SimSession::default();
        session.tick_rate = 20;
        session.previous = Some(WorldSnapshot::new(first - 1));
        session.current = Some(WorldSnapshot::new(first));
        session.alpha = 0.25;
        let height = |s: &SimSession| ascent(WARNING_SECONDS as f32 - seconds_left(s, impact));
        assert_eq!(height(&session), 0.);
        session.previous = session.current.take();
        session.current = Some(WorldSnapshot::new(first + 1));
        let a = height(&session);
        session.alpha = 0.75;
        let b = height(&session);
        assert!(0. < a && a < b && b < ascent(0.05));
        session.previous = None;
        assert!((height(&session) - ascent(0.05)).abs() < 1e-5);
        session.current = Some(WorldSnapshot::new(first + 31));
        assert!((height(&session) - ascent(1.55)).abs() < 1e-5);
    }

    #[test]
    fn only_the_last_impact_has_a_skippable_tail_without_new_ticks() {
        let mut session = SimSession::default();
        let mut world = WorldSnapshot::new(137);
        world.players = vec![
            scene_player(PlayerId(1), "modern_age"),
            scene_player(PlayerId(2), "modern_age"),
        ];
        world.missiles.strikes.push(strike(137));
        world.missiles.fired = 4;
        session.current = Some(world);
        let mut tail = Afterglow::default();
        tail.advance(&session, 1.);
        assert_eq!(tail.0, 0.);
        session.current.as_mut().unwrap().missiles.fired = 5;
        assert!(tail.waiting(&session));
        tail.advance(&session, 0.25);
        tail.advance(&session, 0.);
        assert_eq!(tail.0, 0.25);
        let mut skipped = tail;
        skipped.skip();
        assert!(!skipped.waiting(&session));
        tail.advance(&session, 5.);
        assert_eq!(tail.0, LINGER);
        assert!(!tail.waiting(&session));
        assert_eq!(session.tick(), 137);
        assert!(session.current.as_ref().unwrap().drawn());
    }

    #[test]
    fn the_launch_notice_waits_for_the_last_protected_tick() {
        let setup = shared::SkirmishSetup {
            rules: shared::MatchRules {
                peace: shared::Peace::FiveMinutes,
                start_age: 8,
                ..Default::default()
            },
            extra_humans: 1,
            ..Default::default()
        };
        let me = PlayerId(1);
        let mut session = SimSession::default();
        session.start_remote(20, 42, &setup, me);
        let mut world = WorldSnapshot::new(setup.rules.peace.ticks(20) - 1);
        world.players.push(scene_player(me, "information_age"));
        world.missiles.silos.push(Silo {
            id: EntityId(11),
            owner: me,
            state: SiloState::Preparing { ready_at: 100 },
        });
        session.current = Some(world);
        assert!(notice(&session, None)
            .unwrap()
            .text
            .contains("locked during peace"));
        session.current.as_mut().unwrap().tick += 1;
        assert!(notice(&session, None)
            .unwrap()
            .text
            .contains("Missile ready"));
    }

    #[test]
    fn the_missile_limit_and_warning_are_public_but_readiness_is_private() {
        let id = EntityId(11);
        let owner = PlayerId(1);
        let rival = PlayerId(2);
        let mut world = WorldSnapshot::new(100);
        world.players = vec![
            scene_player(owner, "modern_age"),
            scene_player(rival, "ancient_age"),
        ];
        world.missiles.fired = 1;
        world.missiles.silos.push(Silo {
            id,
            owner,
            state: SiloState::Preparing { ready_at: 100 },
        });
        let mut session = SimSession::default();
        session.tick_rate = 20;
        session.player = owner;
        session.current = Some(world);
        let text = |session: &SimSession| notice(session, None).unwrap().text;
        assert!(text(&session).contains("Missile ready"));
        session.player = rival;
        assert!(text(&session).contains("4 shared"));
        assert!(!text(&session).contains("ready"));
        let world = session.current.as_mut().unwrap();
        world.missiles.fired = 5;
        world.missiles.strikes.push(Strike {
            silo: id,
            owner,
            target: (3, 4),
            impact: 201,
        });
        assert!(text(&session).contains("Match ends in 6 s"));
        session.current.as_mut().unwrap().tick += 1;
        assert!(text(&session).contains("Match ends in 5 s"));
    }
}
