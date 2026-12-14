//! A standalone, presentation-only street. Launch with --miniatures or
//! /play/?miniatures. No account, persistent settings, tick driver or orders.

use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use shared::{BuildingType, EntityId, EntityType, MapKind, PlayerId, UnitType, WorldSnapshot};
use std::f32::consts::{FRAC_1_SQRT_2, PI};

use crate::camera::{CameraHome, CameraSettings, CameraState, MainCamera};
use crate::dev_capture::{scene_piece, scene_player, DEV_CAPTURE_SEED};
use crate::game_state::{update_cultures, GameSetupData, GameState, PlayerCultures};
use crate::render::{self, MatchArtLoading, PrototypeLighting as Light, PrototypeSunPhase};
use crate::session::{MatchInfo, MatchRoster, Seat, SeatKind, SimSession};
use crate::settings::{FrameLimit, RenderScale, Settings};
use crate::ui::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Street,
    Crowd,
    People,
}

#[derive(Resource)]
pub(super) struct Street {
    view: View,
    pub(crate) tents: bool,
    hidden: bool,
    resting: bool,
    reset_view: bool,
    elapsed: f64,
}

pub(super) fn requested() -> Option<Street> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Street::parse(std::env::args().nth(1)?.strip_prefix("--")?)
    }
    #[cfg(target_arch = "wasm32")]
    {
        let url = web_sys::window()?.document()?.url().ok()?;
        let query = web_sys::Url::new(&url).ok()?.search();
        query
            .trim_start_matches('?')
            .split('&')
            .find_map(Street::parse)
    }
}

impl Street {
    fn parse(arg: &str) -> Option<Self> {
        let view = match arg {
            "miniatures" => View::Street,
            "miniatures=crowd" => View::Crowd,
            "miniatures=people" => View::People,
            _ => return None,
        };
        Some(Self {
            view,
            tents: true,
            hidden: false,
            resting: false,
            reset_view: true,
            elapsed: 0.0,
        })
    }
}

pub(super) fn install(app: &mut App, street: Street) {
    app.init_state::<GameState>()
        .add_plugins((
            crate::CameraPlugin,
            crate::PresentationPlugin,
            crate::fog::FogPlugin,
            crate::RenderPlugin,
        ))
        .insert_resource(Settings {
            render_scale: RenderScale::Sharp,
            frame_limit: FrameLimit::Display,
            ..default()
        })
        .insert_resource(render::AutoScale::new(None))
        .insert_resource(Light::Dusk)
        .insert_resource(PrototypeSunPhase(0.69))
        .insert_resource(street)
        .insert_non_send(SimSession::default())
        .init_resource::<MatchRoster>()
        .init_resource::<GameSetupData>()
        .init_resource::<PlayerCultures>()
        .init_resource::<crate::input::InputState>()
        .init_resource::<crate::input::BuildingPlacementState>()
        .init_resource::<crate::input::SelectionState>()
        .init_resource::<crate::ui::Tips>()
        .init_resource::<crate::cities::CityNames>()
        .add_systems(Startup, setup)
        .add_systems(PreUpdate, keys.after(bevy::input::InputSystems))
        .add_systems(
            Update,
            (
                update_cultures,
                show_quarters
                    .after(crate::presentation::sync_presentation)
                    .before(crate::overlays::sync_team_layers),
                animate
                    .after(render::load_match_cultures)
                    .before(crate::presentation::sync_presentation),
                frame_street
                    .after(crate::camera::camera_zoom)
                    .before(render::apply_render_scale),
                render::apply_render_scale.after(crate::camera::camera_zoom),
                crate::pacing::apply_pacing,
            )
                .run_if(in_state(GameState::InGame)),
        )
        .add_systems(
            EguiPrimaryContextPass,
            (theme::install_menu_fonts, controls).chain(),
        );
}

fn setup(
    street: Res<Street>,
    mut setup: ResMut<GameSetupData>,
    mut roster: ResMut<MatchRoster>,
    mut session: NonSendMut<SimSession>,
    mut camera: ResMut<CameraSettings>,
    mut home: ResMut<CameraHome>,
    mut next: ResMut<NextState<GameState>>,
) {
    camera.edge_pan_enabled = false;
    camera.min_zoom = 0.2;
    *home = CameraHome::default();
    setup.select_empire(shared::EmpireId::new("chinese"));
    setup.select_leader(shared::LeaderId::new("qin_shi_huang"));
    setup.map = MapKind::Open;
    setup.seed = DEV_CAPTURE_SEED;
    setup.ai_opponents = 0;
    render::set_player_colors(render::match_colors(0));
    session.info = Some(MatchInfo::new(
        setup.seed,
        &setup.skirmish_setup(),
        (vec![], vec![]),
    ));
    session.seed = setup.seed;
    session.started = true;
    // With no previous snapshot, presentation samples this frame directly.
    if street.view == View::People {
        *roster = people_roster();
        session.show(people_scene(), false);
    } else {
        session.show(scene(street.view == View::Crowd), false);
    }
    next.set(GameState::InGame);
}

// The two straights and two half circles are parameterized by grid
// distance. An ellipse parameterized by angle would speed up on camera.
const RADIUS: f32 = 3.35;
const STRAIGHT: f32 = 6.0;
const HALF: f32 = STRAIGHT + PI * RADIUS;
const SPEED: f32 = 3.5;

fn track(distance: f32) -> Vec2 {
    let d = distance.rem_euclid(2.0 * HALF);
    let t = d % HALF;
    let (u, v) = if t < STRAIGHT {
        (t - STRAIGHT / 2.0, -RADIUS)
    } else {
        let angle = (t - STRAIGHT) / RADIUS;
        (STRAIGHT / 2.0 + RADIUS * angle.sin(), -RADIUS * angle.cos())
    };
    let sign = if d < HALF { 1.0 } else { -1.0 };
    Vec2::new(u + v, v - u) * (sign * FRAC_1_SQRT_2)
}

fn scene(crowd: bool) -> WorldSnapshot {
    let mut world = WorldSnapshot::new(100);
    let owner = PlayerId::PLAYER_1;
    world.players.push(scene_player(owner, "medieval_age"));
    let extent = i32::from(crowd);
    for row in -extent..=extent {
        for column in -extent..=extent {
            let (h, v) = (column as f32 * 9.0, row as f32 * 6.0);
            let center = Vec2::new(v + h, v - h);
            let mut add = |kind, offset: Vec2, facing| {
                let id = EntityId(1 + world.entities.len() as u64);
                let at = center + offset;
                let mut piece = scene_piece(id, owner, kind, at.x, at.y);
                piece.facing = facing;
                world.entities.push(piece);
            };
            add(
                EntityType::Building(BuildingType::Barracks),
                Vec2::new(-2., 2.),
                None,
            );
            add(
                EntityType::Building(BuildingType::Stable),
                Vec2::new(2., -2.),
                None,
            );
            let person = EntityType::Unit(UnitType::Citizen);
            // A pair talking by the drum court and a groom by the paddock.
            add(person, Vec2::new(-4.28, 2.58), Some([0., -1.]));
            add(person, Vec2::new(-4.13, 1.32), Some([0., 1.]));
            add(person, Vec2::new(2.65, -4.0), Some([0., 1.]));
            for _ in 0..3 {
                add(person, Vec2::ZERO, None);
            }
        }
    }
    move_citizens(&mut world, 0.);
    world
}

pub(crate) fn people_roster() -> MatchRoster {
    use shared::Culture::*;
    let seats = [Asian, European, Mediterranean]
        .into_iter()
        .enumerate()
        .map(|(i, culture)| Seat {
            player: PlayerId(i as u8 + 1),
            kind: if i == 0 {
                SeatKind::Human
            } else {
                SeatKind::Other
            },
            name: String::new(),
            empire: culture.key().into(),
            empire_id: None,
            leader: String::new(),
            culture,
        })
        .collect();
    MatchRoster { seats }
}

// All three cultures on the same street. Use the normal roster, research,
// work and movement paths so the renderer chooses every sheet itself.
pub(crate) fn people_scene() -> WorldSnapshot {
    let mut world = scene(false);
    world.players[0].researched_techs.push("scout_2".into());
    for id in [2, 3] {
        world
            .players
            .push(scene_player(PlayerId(id), "medieval_age"));
    }
    world.entities.truncate(5);
    for piece in &mut world.entities[2..4] {
        piece.citizen = Some(shared::CitizenState {
            activity: shared::CitizenActivity::Building,
            building: Some(EntityId(1)),
            facing: Some([-2., 2.]),
        });
    }
    world.entities[4].owner = Some(PlayerId(3));
    for (i, (owner, kind)) in [
        (1, UnitType::Citizen),
        (2, UnitType::Citizen),
        (3, UnitType::Citizen),
        (1, UnitType::Scout),
        (2, UnitType::Merchant),
    ]
    .into_iter()
    .enumerate()
    {
        let at = track(i as f32 * 1.5);
        let mut piece = scene_piece(
            EntityId(6 + i as u64),
            PlayerId(owner),
            EntityType::Unit(kind),
            at.x,
            at.y,
        );
        piece.facing = Some([-1., -1.]);
        world.entities.push(piece);
    }
    world
}

fn move_people(world: &mut WorldSnapshot, info: &MatchInfo, elapsed: f64) {
    for (i, piece) in world.entities[5..].iter_mut().enumerate() {
        let EntityType::Unit(kind) = piece.entity_type else {
            continue;
        };
        let speed = info.unit_def_of(piece.owner, kind).unwrap().speed;
        let distance = (elapsed * f64::from(speed)) % f64::from(2. * HALF);
        let p = track(distance as f32 + i as f32 * 1.5);
        piece.position = [p.x, 0., p.y];
        piece.facing = None;
    }
}

fn move_citizens(world: &mut WorldSnapshot, distance: f32) {
    for (i, block) in world.entities.chunks_exact_mut(8).enumerate() {
        let [x, _, z] = block[0].position;
        let center = Vec2::new(x + 2., z - 2.);
        for (runner, offset) in block[5..].iter_mut().zip([1.6, 10., 27.]) {
            let p = center + track(distance + offset + i as f32 * 2.7);
            runner.position = [p.x, 0., p.y];
        }
    }
}

fn animate(
    time: Res<Time>,
    mut street: ResMut<Street>,
    light: Res<Light>,
    mut phase: ResMut<PrototypeSunPhase>,
    mut session: NonSendMut<SimSession>,
    loading: Res<MatchArtLoading>,
    fog: Option<ResMut<crate::fog::FogOfWar>>,
) {
    if let Some(mut fog) = fog.filter(|fog| !fog.reveal_all) {
        fog.reveal_all = true;
    }
    if loading.0 || time.delta_secs() == 0.0 {
        return;
    }
    if *light == Light::Cycle {
        phase.0 = (phase.0 + time.delta_secs() / 45.0).fract();
    }
    // Keep virtual time running for the landing, idle and lamps. A full
    // pause (Space) would hold the runner in the air.
    if street.resting {
        return;
    }
    street.elapsed += time.delta_secs_f64();
    let session = &mut *session;
    if let (Some(world), Some(info)) = (&mut session.current, &session.info) {
        if street.view == View::People {
            move_people(world, info, street.elapsed);
        } else {
            let distance = street.elapsed * f64::from(SPEED) % f64::from(2. * HALF);
            move_citizens(world, distance as f32);
        }
    }
}

// Both alternatives use the same snapshot, footprint and sim identity.
// Swap the child mask with its base before the team layer copies the anchor.
fn show_quarters(
    street: Res<Street>,
    art: Option<Res<render::ArtAssets>>,
    mut roots: Query<
        (
            &mut crate::presentation::SimVisual,
            &Children,
            &mut Sprite,
            &mut bevy::sprite::Anchor,
        ),
        Without<crate::overlays::TeamLayer>,
    >,
    mut teams: Query<&mut Sprite, With<crate::overlays::TeamLayer>>,
) {
    let key = if street.tents {
        "encampment_asian"
    } else {
        "barracks_asian"
    };
    let Some(def) = art.as_deref().and_then(|art| art.sprite(key)) else {
        return;
    };
    for (mut visual, children, mut sprite, mut anchor) in &mut roots {
        if visual.kind != EntityType::Building(BuildingType::Barracks)
            || sprite.image == def.layers.base
        {
            continue;
        }
        if let Some(mask) = &def.layers.team {
            for child in children.iter() {
                if let Ok(mut team) = teams.get_mut(child) {
                    team.image = mask.clone();
                }
            }
        }
        sprite.image = def.layers.base.clone();
        sprite.custom_size = Some(def.size);
        *anchor = def.anchor;
        if let Some(pick) = def.pick {
            visual.pick = pick;
        }
    }
}

fn frame_street(
    mut street: ResMut<Street>,
    window: Query<&Window>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut CameraState), With<MainCamera>>,
) {
    if !street.reset_view {
        return;
    }
    let (Ok(win), Ok((mut position, mut projection, mut state))) =
        (window.single(), camera.single_mut())
    else {
        return;
    };
    street.reset_view = false;
    let span = if street.view == View::Crowd {
        1820.
    } else {
        640.
    };
    let zoom = (span / win.width().min(win.height() * 2.)).clamp(0.24, 3.);
    position.translation.x = 0.;
    position.translation.y = 10. - 18. * zoom;
    state.zoom = zoom;
    if let Projection::Orthographic(ortho) = &mut *projection {
        ortho.scale = zoom;
    }
}

fn toggle_pause(time: &mut Time<Virtual>) {
    if time.is_paused() {
        time.unpause()
    } else {
        time.pause()
    }
}

fn toggle_slow(time: &mut Time<Virtual>) {
    time.set_relative_speed(if time.relative_speed() == 1. {
        0.25
    } else {
        1.
    });
}

fn keys(
    input: Res<ButtonInput<KeyCode>>,
    mut street: ResMut<Street>,
    mut time: ResMut<Time<Virtual>>,
    mut light: ResMut<Light>,
    mut phase: ResMut<PrototypeSunPhase>,
) {
    for key in input.get_just_pressed() {
        match key {
            KeyCode::Digit1 => *light = Light::Off,
            KeyCode::Digit2 => *light = Light::Dusk,
            KeyCode::Digit3 => *light = Light::Cycle,
            KeyCode::Space => toggle_pause(&mut time),
            KeyCode::KeyB => street.tents = !street.tents,
            KeyCode::KeyR => street.resting = !street.resting,
            KeyCode::KeyL => toggle_slow(&mut time),
            KeyCode::KeyH => street.hidden = !street.hidden,
            KeyCode::KeyF => street.reset_view = true,
            KeyCode::BracketLeft | KeyCode::BracketRight => {
                *light = Light::Cycle;
                let step = if *key == KeyCode::BracketLeft {
                    -1.
                } else {
                    1.
                };
                phase.0 = (phase.0 + step / 24.).rem_euclid(1.);
            }
            _ => {}
        }
    }
}

fn controls(
    mut contexts: EguiContexts,
    mut street: ResMut<Street>,
    mut time: ResMut<Time<Virtual>>,
    mut light: ResMut<Light>,
    phase: Res<PrototypeSunPhase>,
    loading: Res<MatchArtLoading>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if street.hidden {
        return;
    }
    let narrow = ctx.viewport_rect().width() < 730.;
    egui::Area::new("street controls".into())
        .anchor(egui::Align2::CENTER_BOTTOM, [0., -14.])
        .movable(false)
        .show(ctx, |ui| {
            theme::plaque_frame()
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_max_width(if narrow { 300. } else { 704. });
                    ui.horizontal_wrapped(|ui| {
                        for (mode, name) in [
                            (Light::Off, "1   Day"),
                            (Light::Dusk, "2   Dusk"),
                            (Light::Cycle, "3   Cycle"),
                        ] {
                            let button = if *light == mode {
                                theme::atlas_button_primary
                            } else {
                                theme::atlas_button
                            };
                            if button(ui, name, egui::vec2(94., 32.), true).clicked() {
                                *light = mode;
                            }
                        }
                        if !narrow {
                            ui.separator();
                        }
                        let pause = if time.is_paused() { "Resume" } else { "Pause" };
                        if theme::atlas_button(ui, pause, egui::vec2(86., 32.), true).clicked() {
                            toggle_pause(&mut time);
                        }
                        let rest = if street.resting { "R  Run" } else { "R  Rest" };
                        if theme::atlas_button(ui, rest, egui::vec2(78., 32.), true).clicked() {
                            street.resting = !street.resting;
                        }
                        let rate = if time.relative_speed() == 1. {
                            "Slow"
                        } else {
                            "1x"
                        };
                        if theme::atlas_button(ui, rate, egui::vec2(76., 32.), true).clicked() {
                            toggle_slow(&mut time);
                        }
                        if theme::atlas_button(ui, "Recenter", egui::vec2(98., 32.), true).clicked()
                        {
                            street.reset_view = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        let label = if loading.0 {
                            "Loading art".to_owned()
                        } else if *light == Light::Cycle {
                            let mins = (1440. * phase.0) as u32;
                            format!("{:02}:{:02}   [ ]  Shift sun", mins / 60, mins % 60)
                        } else {
                            if street.view == View::People {
                                "Medieval units"
                            } else {
                                "Medieval China"
                            }
                            .to_owned()
                        };
                        let other = if street.tents {
                            "B  Drum tower"
                        } else {
                            "B  Field camp"
                        };
                        if theme::atlas_button(ui, other, egui::vec2(126., 30.), true).clicked() {
                            street.tents = !street.tents;
                        }
                        ui.colored_label(theme::palette::GOLD_BRIGHT, label);
                        if !narrow {
                            const HELP: &str = "  WASD  Pan   Scroll  Zoom   L  Slow   H  Hide";
                            ui.colored_label(theme::palette::PARCHMENT, HELP);
                        }
                    });
                });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn route_is_continuous_at_full_speed_and_clears_both_yards() {
        let step = SPEED / 60.;
        for i in 0..=600 {
            let d = i as f32 * step;
            let p = track(d);
            assert!(((track(d + step) - p).length() - step).abs() < 0.0001);
            for x in [-2., 2.] {
                assert!((p - Vec2::new(x, -x)).abs().max_element() > 1.8);
            }
        }
    }

    #[test]
    fn a_crowd_has_independent_circuits_and_sorted_ids() {
        let mut world = scene(true);
        assert_eq!(world.entities.len(), 72);
        assert!(world.entities.windows(2).all(|p| p[0].id < p[1].id));
        let before = world.entities.clone();
        move_citizens(&mut world, 1.);
        assert_eq!(
            before
                .iter()
                .zip(&world.entities)
                .filter(|(a, b)| a.position != b.position)
                .count(),
            27
        );
    }

    #[test]
    fn people_use_their_own_layers_across_motion_work_and_rest() {
        use crate::overlays::{sync_team_layers, update_silhouettes, Silhouette, TeamLayer};
        use crate::presentation::{sync_presentation, VisualMap};
        use bevy::asset::AssetPlugin;
        use bevy::sprite::Anchor;
        let mut app = App::new();
        app.insert_resource(Street::parse("miniatures=people").unwrap());
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<Image>()
            .init_asset::<TextureAtlasLayout>()
            .init_resource::<crate::input::SelectionState>()
            .init_resource::<crate::input::BuildingPlacementState>()
            .init_resource::<crate::input::InputState>()
            .init_resource::<crate::render::curved_walls::CurvedWallNetwork>()
            .init_resource::<crate::render::HealthBarArt>()
            .init_resource::<crate::render::MatchArtLoading>()
            .init_resource::<crate::crops::FarmStages>()
            .init_resource::<Settings>()
            .init_resource::<VisualMap>()
            .init_resource::<PlayerCultures>()
            .insert_resource(sim::load_empire_data())
            .insert_resource(State::new(GameState::InGame))
            .add_systems(Startup, render::load_art_assets)
            .add_systems(
                Update,
                (
                    update_cultures,
                    render::load_match_cultures,
                    render::load_needed_art,
                    sync_presentation,
                    show_quarters,
                    sync_team_layers,
                    update_silhouettes,
                )
                    .chain(),
            );
        let mut setup = GameSetupData::default();
        setup.select_empire(shared::EmpireId::new("chinese"));
        setup.select_leader(shared::LeaderId::new("qin_shi_huang"));
        setup.ai_opponents = 0;
        let mut sess = SimSession::default();
        sess.info = Some(MatchInfo::new(
            DEV_CAPTURE_SEED,
            &setup.skirmish_setup(),
            (vec![], vec![]),
        ));
        sess.show(people_scene(), false);
        app.insert_resource(people_roster());
        app.insert_non_send(sess).insert_resource(setup);
        app.update();
        let world = app.world_mut();
        let building = world.resource::<VisualMap>().root(EntityId(1)).unwrap();
        for (tents, key) in [
            (true, "encampment_asian"),
            (false, "barracks_asian"),
            (true, "encampment_asian"),
        ] {
            world.resource_mut::<Street>().tents = tents;
            world.run_schedule(Update);
            let def = world.resource::<render::ArtAssets>().sprite(key).unwrap();
            let layer = world
                .get::<Children>(building)
                .unwrap()
                .iter()
                .find(|child| world.get::<TeamLayer>(*child).is_some())
                .unwrap();
            assert_eq!(
                world.get::<Sprite>(building).unwrap().image,
                def.layers.base
            );
            assert_eq!(
                world.get::<Sprite>(layer).unwrap().image,
                *def.layers.team.as_ref().unwrap()
            );
            for entity in [building, layer] {
                assert_eq!(world.get::<Anchor>(entity).unwrap(), &def.anchor);
                assert_eq!(
                    world.get::<Sprite>(entity).unwrap().custom_size,
                    Some(def.size)
                );
            }
        }
        let root = world.resource::<VisualMap>().root(EntityId(6)).unwrap();
        let team = world
            .query_filtered::<(Entity, &ChildOf), With<TeamLayer>>()
            .iter(world)
            .find(|(_, p)| p.parent() == root)
            .unwrap()
            .0;
        let cut = world
            .query::<(Entity, &Silhouette)>()
            .iter(world)
            .find(|(_, p)| p.unit == root)
            .unwrap()
            .0;
        use render::CitizenAnim::{Hammer, Idle, Saw, Walk};
        use shared::Culture::{Asian, European, Mediterranean};
        use UnitType::{Citizen, Merchant, Scout};
        let mut frames = std::collections::BTreeSet::new();
        let mut rows = std::collections::BTreeSet::new();
        let mut elapsed = 0.;
        let mut last = 0;
        for i in 1..=710 {
            let dt = if (100..105).contains(&i) {
                0.
            } else {
                1. / 60.
            };
            let rest = (570..600).contains(&i);
            if !rest {
                elapsed += f64::from(dt);
            }
            {
                let sess = &mut *world.non_send_mut::<SimSession>();
                let snapshot = sess.current.as_mut().unwrap();
                move_people(snapshot, sess.info.as_ref().unwrap(), elapsed);
                // A job arriving mid-stride must replace the jog immediately,
                // even when the client still sees a little travel.
                if i == 410 {
                    snapshot.entities[6].citizen = snapshot.entities[2].citizen.clone();
                } else if i == 411 {
                    snapshot.entities[6].citizen = None;
                }
            }
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(dt));
            world.run_schedule(Update);
            if matches!(i, 10 | 410 | 411 | 590 | 610) {
                let art = world.resource::<render::ArtAssets>();
                let travel = if i == 590 { Idle } else { Walk };
                for (id, kind, culture, action) in [
                    (3, Citizen, Asian, Saw),
                    (4, Citizen, Asian, Hammer),
                    (6, Citizen, Asian, travel),
                    (7, Citizen, European, if i == 410 { Saw } else { travel }),
                    (8, Citizen, Mediterranean, travel),
                    (9, Scout, Asian, travel),
                    (10, Merchant, European, travel),
                ] {
                    let actor = world.resource::<VisualMap>().root(EntityId(id)).unwrap();
                    let sprite = world.get::<Sprite>(actor).unwrap();
                    let clip = art.unit(kind, culture, 2).unwrap().anim(action);
                    assert_eq!(sprite.image, clip.layers.base, "actor {id} tick {i}");
                    if action == Walk {
                        assert_eq!((clip.frames, clip.directions), (16, 16), "actor {id}");
                    }
                    assert_eq!(sprite.texture_atlas.as_ref().unwrap().layout, clip.layout);
                }
            }
            let base = world.get::<Sprite>(root).unwrap();
            for layer in [team, cut] {
                let other = world.get::<Sprite>(layer).unwrap();
                assert_eq!(base.texture_atlas, other.texture_atlas);
                assert_eq!(base.custom_size, other.custom_size);
                assert_eq!(world.get::<Anchor>(root), world.get::<Anchor>(layer));
            }
            let atlas = base.texture_atlas.as_ref().unwrap();
            let layout = world
                .resource::<Assets<TextureAtlasLayout>>()
                .get(&atlas.layout)
                .unwrap();
            assert!(atlas.index < layout.textures.len());
            if i < 570 || i >= 600 {
                assert_eq!(layout.textures.len(), 256, "tick {i}");
                frames.insert(atlas.index % 16);
                rows.insert(atlas.index / 16);
            }
            if (580..600).contains(&i) {
                assert!(layout.textures.len() < 256);
            }
            if dt == 0. {
                assert_eq!(last, atlas.index);
            }
            last = atlas.index;
        }
        assert_eq!(frames.len(), 16);
        assert_eq!(rows.len(), 16);
    }
}
