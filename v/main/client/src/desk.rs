//! Measuring only, never shipped: the desktop game without a window or a sound, on a saved match (`DESK_SAVE`).
//! Logs when the match opens, when all its art is in, how long units had no picture, and what it takes in memory.
//! `DESK_STILL=N`: time stands still until all art is in, and then N frames of a sixtieth pass: two builds show the same.
//! `DESK_FIRST=N`: pictures of the first N frames after the loading picture goes (with `DESK_STILL=1` nothing moves).
//! `DESK_NO_UI=1`: without the interface.
//! `DESK_TIMES=1`: how many pictures are on their way, ten times a second, while a match opens.
//! `DESK_HOUR=H`: the sun stands at H. `DESK_UNITS=1` lists the units there are, before the first picture.
//! `DESK_GALLERY=from-to` in place of a save: pages of every look there is, over the menu, at `DESK_ZOOM`.
//! `DESK_STATE=menu` counts frames of the main menu, `paused` those of a match under the pause menu, `hidden` those of a match whose window
//! is covered by others (then the main camera has no picture to draw into, as on a Mac).
//! `DESK_WINDOW=S` (never on a Mac somebody sits at): the real game in a real window, on a saved match, telling every second for S seconds
//! what it uses.
//! See also `probe.rs` for the words on schedules, pools, frames and the graphics chip.
//! `DESK_SHOTS="name:x,y,zoom;..."` (world px) are saved as `DESK_OUT-name.png`. `DESK_HOLD=S` keeps it running for S seconds.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::texture::GpuImage;
use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot};
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::time::TimeUpdateStrategy;
use bevy::window::PrimaryWindow;

use crate::camera::{CameraState, MainCamera};
use crate::game_state::GameState;
use crate::presentation::{CitizenVisual, SimVisual};
use crate::render::{ArtAssets, MatchArtLoading};
use crate::save_load::LoadGameEvent;

#[path = "desk_probe.rs"]
mod probe;

fn word(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|text| !text.is_empty())
}

pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| word("DESK_SAVE").is_some() || word("DESK_GALLERY").is_some())
}

pub fn hour() -> Option<f32> {
    static HOUR: OnceLock<Option<f32>> = OnceLock::new();
    *HOUR.get_or_init(|| word("DESK_HOUR").map(|h| h.parse().unwrap()))
}

/// Nothing of the interface is painted over the pictures.
fn hide_interface(mut outputs: Query<&mut bevy_egui::EguiRenderOutput>) {
    if word("DESK_GALLERY").is_some() || word("DESK_NO_UI").is_some() {
        for mut output in &mut outputs {
            output.paint_jobs.clear();
        }
    }
}

/// A page of looks: what is shown, and for how long all of it has been here.
#[derive(Default)]
struct Hall {
    page: Option<usize>,
    looks: Vec<(String, crate::render::CitizenArt)>,
    shown: Vec<Entity>,
    calm: u32,
    saving: bool,
}

#[allow(clippy::too_many_arguments)]
fn gallery(
    mut commands: Commands,
    art: Option<ResMut<ArtAssets>>,
    server: Res<AssetServer>,
    run: Res<Run>,
    mut layouts: ResMut<Assets<TextureAtlasLayout>>,
    mut hall: Local<Hall>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
    windows: Query<&Window>,
    capturing: Query<(), With<Capturing>>,
    mut exit: MessageWriter<AppExit>,
) {
    use crate::overlays::{silhouette_tint, team_layer_sprite, team_tint, TeamLayer};
    let Some(pages) = word("DESK_GALLERY") else { return };
    let (Some(mut art), Ok(window)) = (art, windows.single()) else { return };
    let (from, to) = pages.split_once('-').unwrap();
    let (from, to): (usize, usize) = (from.parse().unwrap(), to.parse().unwrap());
    let zoom = word("DESK_ZOOM").map_or(1.0, |z| z.parse::<f32>().unwrap());
    for (mut at, mut projection) in &mut cameras {
        (at.translation.x, at.translation.y) = (0.0, 0.0);
        if let Projection::Orthographic(projection) = &mut *projection {
            projection.scale = zoom;
        }
    }
    if hall.saving {
        if capturing.is_empty() {
            hall.saving = false;
            for entity in std::mem::take(&mut hall.shown) {
                commands.entity(entity).despawn();
            }
            hall.page = hall.page.map(|page| page + 1);
            hall.looks.clear();
        }
        return;
    }
    let page = hall.page.unwrap_or(from);
    if page > to {
        exit.write(AppExit::Success);
        return;
    }
    if !hall.looks.is_empty() {
        let waits = hall.looks.iter().flat_map(|(_, look)| look.desk_ids()).any(|id| art.desk_awaits(&server, id));
        hall.calm = if waits { 0 } else { hall.calm + 1 };
        if hall.calm == 30 {
            let path = format!("{}-g{page:02}.png", word("DESK_OUT").unwrap_or("desk".into()));
            commands
                .spawn(Screenshot(bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
                    handle: run.target.clone().unwrap(),
                    scale_factor: window.scale_factor(),
                })))
                .observe(save_to_disk(path));
            hall.saving = true;
        }
        return;
    }
    let count = word("DESK_LOOKS").map_or(4, |n| n.parse::<usize>().unwrap());
    commands.insert_resource(ClearColor(Color::srgb_u8(116, 120, 72)));
    let (all, looks) = art.desk_looks(&server, &mut layouts, page * count, count);
    println!("DESK gallery page {page} of {}: {:?}", all.div_ceil(count), looks.iter().map(|(name, _)| name).collect::<Vec<_>>());
    if looks.is_empty() {
        exit.write(AppExit::Success);
        return;
    }
    // Ships are far larger than people.
    let widest = looks.iter().flat_map(|(_, look)| look.desk_clips()).map(|sheet| sheet.size.max_element()).fold(0.0, f32::max);
    let square = Vec2::splat(if widest > 100.0 { 130.0 } else { 90.0 });
    let room = Vec2::new(window.width(), window.height()) * zoom;
    let columns = (room.x / square.x) as usize;
    let mut place = 0;
    let mut depth = 1.0;
    let mut next = || {
        let at = Vec2::new((place % columns) as f32 + 0.5, (place / columns) as f32 + 0.5);
        place += 1;
        Vec2::new(-room.x / 2.0, room.y / 2.0) + at * square * Vec2::new(1.0, -1.0)
    };
    let mut shown = Vec::new();
    for (n, (name, look)) in looks.iter().enumerate() {
        let owner = Some(shared::PlayerId(((page * count + n) % 8) as u8 + 1));
        let tint = team_tint(owner);
        for (clip, sheet) in look.desk_clips().into_iter().enumerate() {
            let (rows, frames) = (sheet.directions, sheet.frames);
            let cells = [
                (0, clip % frames),
                (rows / 4 + clip % 2, frames / 2),
                ((rows / 2 + 1) % rows, frames - 1),
                (rows - 1, (clip + 1) % frames),
            ];
            let sprite = |cell: (usize, usize)| Sprite {
                image: sheet.layers.base.clone(),
                custom_size: Some(sheet.size),
                texture_atlas: Some(TextureAtlas {
                    layout: sheet.layout.clone(),
                    index: cell.0 * frames + cell.1,
                }),
                ..default()
            };
            let mut hang = |body: Sprite, tint: Option<Color>| {
                let at = next() + body.custom_size.unwrap() * sheet.anchor.0;
                depth += 0.01;
                println!("DESK hung {name} clip {clip} at {:.0},{:.0}", at.x, at.y);
                let root = commands.spawn((body.clone(), sheet.anchor, Transform::from_translation(at.round().extend(depth)))).id();
                if let (Some(tint), Some(team)) = (tint, &sheet.layers.team) {
                    commands.spawn((
                        TeamLayer { tint },
                        team_layer_sprite(&body, team.clone(), tint),
                        sheet.anchor,
                        Transform::from_xyz(0.0, 0.0, 0.00001),
                        ChildOf(root),
                    ));
                }
                shown.push(root);
            };
            for cell in cells {
                hang(sprite(cell), Some(tint));
            }
            if let Some(outline) = &sheet.layers.silhouette {
                hang(Sprite { image: outline.clone(), color: silhouette_tint(owner), ..sprite(cells[1]) }, None);
            }
        }
    }
    hall.page = Some(page);
    hall.calm = 0;
    hall.shown = shown;
    hall.looks = looks;
}

/// Bytes of textures in graphics memory, and of the 8-bit ones among them.
static TEXTURES: AtomicU64 = AtomicU64::new(0);
static BYTES_8: AtomicU64 = AtomicU64::new(0);
static COUNT: AtomicU64 = AtomicU64::new(0);

#[derive(Default, PartialEq, Clone, Copy, Debug)]
enum Stage {
    #[default]
    Menu,
    Loading,
    Open,
    Settled,
    Chip,
    Shots,
    Done,
}

#[derive(Resource)]
struct Run {
    stage: Stage,
    frames: u32,
    calm: u32,
    asked: Instant,
    last: Instant,
    opened: Option<f32>,
    worst: f32,
    slow: u32,
    missing: HashMap<Entity, (Instant, f32, bool)>,
    cpu: Option<(f64, Instant)>,
    target: Option<Handle<Image>>,
    shots: Vec<(String, f32, f32, f32)>,
    saving: bool,
    until: Option<Instant>,
    noted: f32,
    first: u32,
    probe: Option<probe::Start>,
    turns: probe::Turns,
}

pub fn configure(app: &mut App, plugins: bevy::app::PluginGroupBuilder) -> bevy::app::PluginGroupBuilder {
    if !on() {
        return plugins;
    }
    let size = word("DESK_SIZE").unwrap_or("1600x900".into());
    let (w, h) = size.split_once('x').unwrap();
    let (w, h): (f32, f32) = (w.parse().unwrap(), h.parse().unwrap());
    let mut resolution = bevy::window::WindowResolution::new(w as u32, h as u32);
    if let Some(scale) = word("DESK_SCALE").filter(|s| s != "1") {
        resolution.set_scale_factor(scale.parse().unwrap());
        resolution.set(w, h);
    }
    let shots = word("DESK_SHOTS").unwrap_or_default();
    let shots = shots.split(';').filter(|shot| !shot.is_empty()).map(|shot| {
        let (name, at) = shot.split_once(':').unwrap();
        let at: Vec<f32> = at.split(',').map(|n| n.parse().unwrap()).collect();
        (name.to_owned(), at[0], at[1], at[2])
    });
    let now = Instant::now();
    app.insert_resource(Run {
        stage: Stage::Menu,
        frames: 0,
        calm: 0,
        asked: now,
        last: now,
        opened: None,
        worst: 0.0,
        slow: 0,
        missing: HashMap::new(),
        cpu: None,
        target: None,
        shots: shots.collect(),
        saving: false,
        until: None,
        noted: 0.0,
        first: 0,
        probe: None,
        turns: Default::default(),
    })
    .insert_resource(bevy_egui::EguiGlobalSettings {
        enable_ime: false,
        ..default()
    })
    .init_resource::<bevy::winit::WinitSettings>()
    .add_systems(Update, (point_camera.run_if(|| word("DESK_WINDOW").is_none()), gallery))
    .add_systems(PostUpdate, cover.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility))
    .add_systems(PostUpdate, hide_interface.after(bevy_egui::EguiPostUpdateSet::PostProcessOutput))
    .add_systems(Last, drive);
    if word("DESK_WINDOW").is_some() {
        return probe::plugins(plugins);
    }
    let fps = probe::number("DESK_FPS", 60);
    let wait = if fps == 0 { Duration::ZERO } else { Duration::from_secs_f64(1.0 / f64::from(fps)) };
    probe::plugins(plugins)
        .disable::<bevy::winit::WinitPlugin>()
        .set(WindowPlugin {
            primary_window: Some(Window {
                visible: false,
                focused: false,
                resolution,
                ..default()
            }),
            ..default()
        })
        .add(bevy::app::ScheduleRunnerPlugin::run_loop(wait))
}

/// Once the render app is there.
pub fn count_textures(app: &mut App) {
    if !on() {
        return;
    }
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.add_systems(Render, weigh.after(RenderSystems::PrepareAssets));
    }
    probe::set_up(app);
}

/// Under `DESK_STATE=hidden` others cover the window once the match has settled.
fn cover(
    run: Res<Run>,
    mut told: Local<bool>,
    mut news: MessageWriter<bevy::window::WindowOccluded>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut camera: Query<&mut Camera, With<MainCamera>>,
) {
    if word("DESK_STATE").as_deref() != Some("hidden") || run.stage != Stage::Settled || run.frames < 60 || run.frames > 170 + probe::number("DESK_FRAMES", 600) {
        return;
    }
    if let (false, Ok(window)) = (*told, window.single()) {
        news.write(bevy::window::WindowOccluded { window, occluded: true });
        *told = true;
    }
    for mut camera in &mut camera {
        camera.is_active = false;
    }
}

fn weigh(images: Res<RenderAssets<GpuImage>>, mut frame: Local<u32>) {
    *frame += 1;
    if *frame % 30 != 0 {
        return;
    }
    let (mut all, mut eight, mut count) = (0, 0, 0);
    for (_, image) in images.iter() {
        let texture = &image.texture;
        let texel = u64::from(texture.format().block_copy_size(None).unwrap_or(4));
        let mut bytes = u64::from(texture.width()) * u64::from(texture.height()) * u64::from(texture.depth_or_array_layers()) * texel;
        if texture.mip_level_count() > 1 {
            bytes = bytes * 4 / 3;
        }
        all += bytes;
        count += 1;
        if texel == 1 {
            eight += bytes;
        }
    }
    TEXTURES.store(all, Relaxed);
    BYTES_8.store(eight, Relaxed);
    COUNT.store(count, Relaxed);
}

fn point_camera(
    mut run: ResMut<Run>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut camera: Query<&mut bevy::camera::RenderTarget, With<MainCamera>>,
) {
    if run.target.is_some() {
        return;
    }
    let (Ok(window), Ok(mut target)) = (windows.single(), camera.single_mut()) else {
        return;
    };
    let mut image = Image::new_target_texture(
        window.physical_width(),
        window.physical_height(),
        bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb,
        None,
    );
    image.data = None;
    image.copy_on_resize = false;
    let handle = images.add(image);
    *target = bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
        handle: handle.clone(),
        scale_factor: window.scale_factor(),
    });
    run.target = Some(handle);
}

/// (now, at most) megabytes the process holds, graphics memory included (the Mac has one memory for both).
#[cfg(target_os = "macos")]
fn footprint() -> (u64, u64) {
    let mut info: libc::rusage_info_v4 = unsafe { std::mem::zeroed() };
    unsafe {
        libc::proc_pid_rusage(
            std::process::id() as i32,
            libc::RUSAGE_INFO_V4,
            (&raw mut info).cast(),
        )
    };
    (info.ri_phys_footprint / 1_000_000, info.ri_lifetime_max_phys_footprint / 1_000_000)
}
#[cfg(not(target_os = "macos"))]
fn footprint() -> (u64, u64) {
    (0, 0)
}

fn cpu_seconds() -> f64 {
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
    let seconds = |time: libc::timeval| time.tv_sec as f64 + time.tv_usec as f64 / 1e6;
    seconds(usage.ru_utime) + seconds(usage.ru_stime)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn drive(
    mut run: ResMut<Run>,
    (state, loading, art, server, mut next): (Res<State<GameState>>, Res<MatchArtLoading>, Option<Res<ArtAssets>>, Res<AssetServer>, ResMut<NextState<GameState>>),
    mut load: MessageWriter<LoadGameEvent>,
    mut clock: ResMut<TimeUpdateStrategy>,
    mut camera: Query<(&mut Transform, &mut Projection, &mut CameraState), With<MainCamera>>,
    units: Query<(Entity, &SimVisual, &Sprite, &Visibility), With<CitizenVisual>>,
    places: Query<(Entity, &SimVisual, &Sprite, &GlobalTransform, &InheritedVisibility), With<CitizenVisual>>,
    (capturing, cameras): (Query<(), With<Capturing>>, Query<&Camera>),
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let (Some(art), None) = (art, word("DESK_GALLERY")) else { return };
    let still = word("DESK_STILL").map(|n| n.parse::<u32>().unwrap());
    let now = Instant::now();
    let took = (now - run.last).as_secs_f32() * 1000.0;
    run.last = now;
    run.frames += 1;
    let since = |at: Instant| (now - at).as_secs_f32();
    match run.stage {
        Stage::Menu => {
            // Whatever the desktop loads ahead of any match comes first.
            run.calm = if art.desk_waiting(&server) == 0 { run.calm + 1 } else { 0 };
            if run.calm < 60 {
                return;
            }
            if word("DESK_STATE").as_deref() == Some("menu") {
                let frames = probe::number("DESK_FRAMES", 600);
                let n = run.calm - 60;
                if n > 60 {
                    probe::frame(took);
                }
                if n == 60 {
                    run.probe = Some(probe::start());
                }
                if n == 60 + frames {
                    probe::report(run.probe.as_ref().unwrap(), frames);
                    run.stage = Stage::Done;
                }
                return;
            }
            let (memory, _) = footprint();
            println!("DESK menu after {:.2} s, {memory} MB, textures {} MB", since(run.asked), TEXTURES.load(Relaxed) / 1_000_000);
            if still.is_some() {
                *clock = TimeUpdateStrategy::ManualDuration(Duration::ZERO);
            }
            run.asked = now;
            run.stage = Stage::Loading;
            load.write(LoadGameEvent { key: word("DESK_SAVE").unwrap() });
        }
        Stage::Loading | Stage::Open => {
            run.worst = run.worst.max(took);
            run.slow += u32::from(took > 50.0);
            if word("DESK_TIMES").is_some() && since(run.asked) > run.noted + 0.1 {
                run.noted = since(run.asked);
                println!("DESK at {:.2} s: frame {} took {took:.0} ms, {} pictures on their way", run.noted, run.frames, art.desk_waiting(&server));
            }
            if run.stage == Stage::Loading {
                if *state.get() == GameState::InGame && !loading.opening() && !loading.waiting() {
                    run.opened = Some(since(run.asked));
                    run.stage = Stage::Open;
                    println!("DESK opened after {:.2} s, longest frame {:.0} ms", since(run.asked), run.worst);
                    run.worst = 0.0;
                    run.slow = 0;
                } else {
                    return;
                }
            }
            let first = word("DESK_FIRST").map_or(0, |n| n.parse::<u32>().unwrap());
            if run.first < first {
                let path = format!("{}-first{:02}.png", word("DESK_OUT").unwrap_or("desk".into()), run.first);
                println!("DESK first {} at {:.3} s", run.first, since(run.asked));
                run.first += 1;
                commands
                    .spawn(Screenshot(bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
                        handle: run.target.clone().unwrap(),
                        scale_factor: word("DESK_SCALE").map_or(1.0, |s| s.parse().unwrap()),
                    })))
                    .observe(save_to_disk(path));
            }
            for (unit, visual, sprite, visible) in &units {
                let shows = visual.revealed && *visible != Visibility::Hidden;
                let here = !art.desk_awaits(&server, sprite.image.id().untyped());
                let gone = run.missing.entry(unit).or_insert((now, 0.0, false));
                if shows && !here {
                    gone.2 = true;
                    gone.1 = (now - gone.0).as_secs_f32() * 1000.0;
                } else if !gone.2 {
                    gone.0 = now;
                }
            }
            run.calm = if art.desk_waiting(&server) == 0 { run.calm + 1 } else { 0 };
            if run.calm < 20 || run.first < first || (first > 0 && !capturing.is_empty()) {
                return;
            }
            let bare = run.missing.values().filter(|gone| gone.2).count();
            let longest = run.missing.values().map(|gone| gone.1).fold(0.0, f32::max);
            println!(
                "DESK all art in after {:.2} s; since it opened: longest frame {:.0} ms, {} over 50 ms; {bare} units without a picture, for up to {longest:.0} ms",
                since(run.asked), run.worst, run.slow
            );
            run.stage = Stage::Settled;
            run.frames = 0;
            if still.is_some() {
                *clock = TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0));
            }
        }
        Stage::Settled => {
            if let Some(frames) = still {
                if run.frames == frames {
                    *clock = TimeUpdateStrategy::ManualDuration(Duration::ZERO);
                    run.frames = 0;
                    run.stage = if word("DESK_GPU").is_some() || word("DESK_COUNT").is_some() { Stage::Chip } else { Stage::Shots };
                }
                return;
            }
            if let Some(seconds) = word("DESK_WINDOW").map(|s| s.parse::<f32>().unwrap()) {
                let until = *run.until.get_or_insert(now + Duration::from_secs_f32(seconds));
                let (began, at) = *run.cpu.get_or_insert((cpu_seconds(), now));
                probe::frame(took);
                if since(at) >= 1.0 {
                    let left = until.saturating_duration_since(now).as_secs_f32();
                    probe::second(seconds - left, since(at), cpu_seconds() - began, cameras.iter().filter(|c| c.is_active).count());
                    run.cpu = Some((cpu_seconds(), now));
                }
                if now >= until {
                    run.stage = Stage::Done;
                }
                return;
            }
            let frames = probe::number("DESK_FRAMES", 600);
            if run.frames == 60 && word("DESK_STATE").as_deref() == Some("paused") {
                next.set(GameState::Paused);
            }
            if run.frames > 180 {
                probe::frame(took);
            }
            if run.frames == 180 {
                run.probe = Some(probe::start());
            }
            if run.frames == 180 + frames {
                probe::report(run.probe.as_ref().unwrap(), frames);
            }
            if run.frames == 180 {
                run.cpu = Some((cpu_seconds(), now));
            }
            if run.frames == 180 + frames {
                let (cpu, at) = run.cpu.unwrap();
                let (memory, most) = footprint();
                println!(
                    "DESK settled: {memory} MB held, {most} MB at most; textures {} MB in {} ({} MB at 8 bits); {:.2} ms of processor time a frame, {:.1} frames a second",
                    TEXTURES.load(Relaxed) / 1_000_000, COUNT.load(Relaxed), BYTES_8.load(Relaxed) / 1_000_000,
                    (cpu_seconds() - cpu) * 1000.0 / f64::from(frames), frames as f32 / since(at)
                );
                run.frames = 0;
                run.stage = Stage::Shots;
                let hold = word("DESK_HOLD").map_or(0.0, |s| s.parse().unwrap());
                run.until = Some(now + Duration::from_secs_f32(hold));
            }
        }
        Stage::Chip => {
            if run.turns.next(probe::number("DESK_GPU", 3)) {
                run.frames = 0;
                run.stage = Stage::Shots;
            }
        }
        Stage::Shots => {
            if run.until.is_some_and(|until| now < until) {
                return;
            }
            if run.saving {
                if capturing.is_empty() {
                    run.saving = false;
                    run.shots.remove(0);
                    run.frames = 0;
                }
                return;
            }
            let Some((name, x, y, zoom)) = run.shots.first().cloned() else {
                run.stage = Stage::Done;
                return;
            };
            let (mut at, mut projection, mut camera) = camera.single_mut().unwrap();
            if zoom > 0.0 {
                (at.translation.x, at.translation.y, camera.zoom) = (x, y, zoom);
                if let Projection::Orthographic(ortho) = &mut *projection {
                    ortho.scale = zoom;
                }
            }
            if run.frames < probe::number("DESK_SETTLE", 30) || art.desk_waiting(&server) > 0 {
                return;
            }
            if word("DESK_UNITS").is_some() && run.until.is_none() {
                run.until = Some(now);
                for (_, _, sprite, at, visible) in &places {
                    let path = server.get_path(sprite.image.id()).map(|path| path.to_string());
                    if visible.get() {
                        println!("DESK unit {} at {:.0},{:.0}", path.unwrap_or_default(), at.translation().x, at.translation().y);
                    }
                }
            }
            println!("DESK shot {name} at {:.0},{:.0} zoom {}", at.translation.x, at.translation.y, camera.zoom);
            let scale: f32 = word("DESK_SCALE").map_or(1.0, |s| s.parse().unwrap());
            let path = format!("{}-{name}.png", word("DESK_OUT").unwrap_or("desk".into()));
            commands
                .spawn(Screenshot(bevy::camera::RenderTarget::Image(bevy::camera::ImageRenderTarget {
                    handle: run.target.clone().unwrap(),
                    scale_factor: scale,
                })))
                .observe(save_to_disk(path));
            run.saving = true;
        }
        Stage::Done => {
            exit.write(AppExit::Success);
        }
    }
}
