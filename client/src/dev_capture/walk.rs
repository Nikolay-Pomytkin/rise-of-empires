//! Walk through the game by a script and photograph what comes up: the
//! menus, the settings, the saves, or a match with its panels open. Without
//! a window, and without the computer's own pointer and keys.
//!
//!   ROE_STEPS="click Settings; shot settings; click Keys; shot keys" \
//!     cargo run -p client -- --dev-capture walk out.png 1280x720
//!
//! writes `out_settings.png` and `out_keys.png`, and beside each a list of
//! everything drawn on it (`out_keys.json`): the words, where they stand and
//! what they are cut to, for looking for words that overlap or don't fit.
//!
//! This is the real game, with the player's own settings and saves: set HOME
//! to a folder made for it. Given with a `hud_` scene, the steps walk through
//! that match instead (see [`super::hud`]), and only their shots are taken.
//!
//! The steps, with `;` or a new line between them, or `@` and a file's name:
//!
//! - `click`, `double`, `right` or `hover`, and the words to do it at (the
//!   topmost ones like that, `Settings#2` the next), or a point (`640,360`).
//! - `away`: the pointer leaves the window.
//! - `key Escape`, `type some words`, `scroll -300` (at the pointer).
//! - `wait 30` frames, `until` some words are on the screen.
//! - `size 1920x1080` and `ui 1.2`, the interface's size.
//! - `select army`: anything `hud_` takes, with the camera on it.
//! - `play 10`: seconds of the match, at once.
//! - `shot name`.

use std::collections::VecDeque;
use std::path::PathBuf;

use bevy::camera::RenderTarget;
use bevy::ecs::system::NonSendMut;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Capturing, Screenshot};
use bevy::window::PrimaryWindow;
use bevy_egui::egui;
use bevy_egui::{EguiFullOutput, EguiInput, EguiPostUpdateSet, EguiPreUpdateSet};

use crate::camera::MainCamera;

/// Frames a step waits for its words before the walk gives up.
const PATIENCE: u32 = 60 * 90;

#[derive(Clone, Debug, PartialEq)]
enum Spot {
    /// The words there, and which of them, the topmost first.
    Words(String, usize),
    At(egui::Pos2),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Once,
    Twice,
    Right,
    Hover,
}

#[derive(Clone, Debug, PartialEq)]
enum Step {
    Point(Press, Spot),
    Away,
    Key(KeyCode, egui::Key),
    Type(String),
    Scroll(f32),
    Wait(u32),
    Until(String),
    Size(f32, f32),
    Ui(f32),
    Select(String),
    Play(u32),
    Shot(String),
}

impl Step {
    fn parse(line: &str) -> Option<Self> {
        let (verb, rest) = line.split_once(' ').unwrap_or((line, ""));
        let rest = rest.trim();
        let press = |press| Some(Step::Point(press, spot(rest)?));
        match verb {
            "click" => press(Press::Once),
            "double" => press(Press::Twice),
            "right" => press(Press::Right),
            "hover" => press(Press::Hover),
            "away" => Some(Step::Away),
            "key" => key(rest).map(|(code, key)| Step::Key(code, key)),
            "type" => Some(Step::Type(rest.to_owned())),
            "scroll" => rest.parse().ok().map(Step::Scroll),
            "wait" => rest.parse().ok().map(Step::Wait),
            "until" => Some(Step::Until(rest.to_owned())),
            "size" => {
                let (width, height) = rest.split_once('x')?;
                Some(Step::Size(width.parse().ok()?, height.parse().ok()?))
            }
            "ui" => rest.parse().ok().map(Step::Ui),
            "select" => Some(Step::Select(rest.to_owned())),
            "play" => rest.parse().ok().map(Step::Play),
            "shot" => Some(Step::Shot(rest.to_owned())),
            _ => None,
        }
    }
}

fn spot(text: &str) -> Option<Spot> {
    let number = |text: &str| text.trim().parse::<f32>().ok();
    if let Some((x, y)) = text.split_once(',') {
        if let (Some(x), Some(y)) = (number(x), number(y)) {
            return Some(Spot::At(egui::pos2(x, y)));
        }
    }
    let (words, which) = match text.rsplit_once('#') {
        Some((words, which)) => (words, which.parse().ok()?),
        None => (text, 1),
    };
    (!words.is_empty() && which > 0).then(|| Spot::Words(words.trim().to_owned(), which - 1))
}

/// A key by its name in `KeyCode`: `Escape`, `KeyG`, `Digit1`, `ArrowUp`.
fn key(name: &str) -> Option<(KeyCode, egui::Key)> {
    let short = name.trim_start_matches("Key").trim_start_matches("Digit");
    let key = egui::Key::from_name(short)?;
    let code = [
        ("Escape", KeyCode::Escape),
        ("Enter", KeyCode::Enter),
        ("Tab", KeyCode::Tab),
        ("Space", KeyCode::Space),
        ("Delete", KeyCode::Delete),
        ("ArrowUp", KeyCode::ArrowUp),
        ("ArrowDown", KeyCode::ArrowDown),
        ("ArrowLeft", KeyCode::ArrowLeft),
        ("ArrowRight", KeyCode::ArrowRight),
        ("Digit1", KeyCode::Digit1),
        ("Digit2", KeyCode::Digit2),
        ("F3", KeyCode::F3),
        ("KeyA", KeyCode::KeyA),
        ("KeyB", KeyCode::KeyB),
        ("KeyC", KeyCode::KeyC),
        ("KeyE", KeyCode::KeyE),
        ("KeyG", KeyCode::KeyG),
        ("KeyP", KeyCode::KeyP),
        ("KeyQ", KeyCode::KeyQ),
        ("KeyR", KeyCode::KeyR),
        ("KeyT", KeyCode::KeyT),
        ("KeyX", KeyCode::KeyX),
        ("Backquote", KeyCode::Backquote),
    ]
    .into_iter()
    .find_map(|(known, code)| (known == name).then_some(code))?;
    Some((code, key))
}

/// The script, if there is one.
pub(super) fn steps() -> Option<String> {
    let script = std::env::var("ROE_STEPS").ok()?;
    match script.strip_prefix('@') {
        Some(path) => Some(std::fs::read_to_string(path).expect("the file of steps")),
        None => Some(script),
    }
}

/// Something egui painted, as it is listed beside a picture.
#[derive(Clone, Debug, serde::Serialize)]
struct Drawn {
    what: &'static str,
    /// Left, top, right, bottom, in points.
    at: [f32; 4],
    cut_to: [f32; 4],
    #[serde(skip_serializing_if = "String::is_empty")]
    words: String,
    /// Words left out for want of room, ending in "…".
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    elided: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    rows: Vec<String>,
    size: f32,
    color: [u8; 4],
}

impl Drawn {
    fn area(sides: [f32; 4]) -> egui::Rect {
        egui::Rect::from_min_max(
            egui::pos2(sides[0], sides[1]),
            egui::pos2(sides[2], sides[3]),
        )
    }

    fn seen(&self) -> egui::Rect {
        Self::area(self.at).intersect(Self::area(self.cut_to))
    }
}

fn list(shapes: &[egui::epaint::ClippedShape]) -> Vec<Drawn> {
    fn add(shape: &egui::Shape, clip: egui::Rect, out: &mut Vec<Drawn>) {
        let sides = |r: egui::Rect| [r.left(), r.top(), r.right(), r.bottom()];
        let rect = shape.visual_bounding_rect();
        let mut one = Drawn {
            what: "shape",
            at: sides(rect),
            cut_to: sides(clip),
            words: String::new(),
            elided: false,
            rows: Vec::new(),
            size: 0.,
            color: [0; 4],
        };
        match shape {
            egui::Shape::Noop => return,
            egui::Shape::Vec(shapes) => {
                shapes.iter().for_each(|shape| add(shape, clip, out));
                return;
            }
            egui::Shape::Text(text) => {
                let format = text.galley.job.sections.first().map(|s| &s.format);
                one.what = "words";
                one.words.clone_from(&text.galley.job.text);
                one.elided = text.galley.elided;
                one.rows = text.galley.rows.iter().map(|row| row.text()).collect();
                one.size = format.map_or(0., |format| format.font_id.size);
                let own = format.map(|format| format.color);
                let ink = text.override_text_color.or(own).unwrap_or_default();
                let ink = if ink == egui::Color32::PLACEHOLDER {
                    text.fallback_color
                } else {
                    ink
                };
                one.color = ink.gamma_multiply(text.opacity_factor).to_array();
            }
            egui::Shape::Rect(shape) => {
                one.what = if shape.brush.is_some() {
                    "picture"
                } else {
                    "box"
                };
                one.color = shape.fill.to_array();
            }
            egui::Shape::Mesh(mesh) => {
                one.what = if mesh.texture_id == egui::TextureId::default() {
                    "mesh"
                } else {
                    "picture"
                };
                one.color = mesh.vertices.first().map_or([0; 4], |v| v.color.to_array());
            }
            _ => {}
        }
        if rect.is_finite() && rect.intersects(clip) {
            out.push(one);
        } else if one.what == "words" {
            // Words that can't be seen at all are worth knowing about, too.
            one.what = "hidden words";
            out.push(one);
        }
    }
    let mut out = Vec::new();
    for shape in shapes {
        add(&shape.shape, shape.clip_rect, &mut out);
    }
    out
}

#[derive(Resource)]
pub(crate) struct Walk {
    steps: VecDeque<Step>,
    /// Frames into the first of the steps.
    frame: u32,
    /// Frames it has looked for its words.
    looked: u32,
    pointer: egui::Pos2,
    drawn: Vec<Drawn>,
    output: PathBuf,
    /// Held back until a match to walk through is ready.
    pub(super) held: bool,
}

impl Walk {
    pub(super) fn new(script: &str, output: PathBuf, held: bool) -> Self {
        let steps = script
            .split([';', '\n'])
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| Step::parse(line).unwrap_or_else(|| panic!("no such step: {line}")))
            .collect();
        Self {
            steps,
            frame: 0,
            looked: 0,
            pointer: egui::Pos2::ZERO,
            drawn: Vec::new(),
            output,
            held,
        }
    }

    pub(super) fn install(self, app: &mut App) {
        app.insert_resource(self)
            // The pace of a window's frames is set on this, and there is none.
            .init_resource::<bevy::winit::WinitSettings>()
            .add_systems(
                PreUpdate,
                act.after(EguiPreUpdateSet::ProcessInput)
                    .before(EguiPreUpdateSet::BeginPass),
            )
            .add_systems(Update, aim_the_camera)
            .add_systems(
                PostUpdate,
                look.after(EguiPostUpdateSet::EndPass)
                    .before(EguiPostUpdateSet::ProcessOutput),
            )
            .add_systems(Last, carry_on);
    }

    fn file(&self, name: &str, ending: &str) -> PathBuf {
        let stem = self.output.file_stem().map(|s| s.to_string_lossy());
        let stem = stem.unwrap_or("walk".into());
        self.output
            .with_file_name(format!("{stem}_{name}.{ending}"))
    }

    fn find(&self, spot: &Spot) -> Option<egui::Pos2> {
        let (words, which) = match spot {
            Spot::At(point) => return Some(*point),
            Spot::Words(words, which) => (words, *which),
        };
        let places = |fits: &dyn Fn(&str) -> bool| {
            let mut places: Vec<egui::Pos2> = Vec::new();
            for one in self.drawn.iter().rev().filter(|one| one.what == "words") {
                let at = one.seen();
                // Words drawn twice, for their shadow, are in one place.
                if fits(one.words.trim())
                    && at.is_positive()
                    && places.iter().all(|old| old.distance(at.center()) > 6.)
                {
                    places.push(at.center());
                }
            }
            places
        };
        // Words that are only part of others count where none stand alone.
        let mut found = places(&|text: &str| text == words);
        if found.is_empty() {
            found = places(&|text: &str| text.contains(words.as_str()));
        }
        found.get(which).copied()
    }
}

/// Draw into a picture as large as the window would be.
fn aim_the_camera(
    walk: Res<Walk>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut images: ResMut<Assets<Image>>,
    mut camera: Query<&mut RenderTarget, With<MainCamera>>,
) {
    let (false, Ok(window), Ok(mut target)) = (walk.held, windows.single(), camera.single_mut())
    else {
        return;
    };
    let size = window.physical_size();
    let ready = match &*target {
        RenderTarget::Image(old) => images
            .get(&old.handle)
            .is_some_and(|image| image.size() == size),
        _ => false,
    };
    if ready || size.x == 0 || size.y == 0 {
        return;
    }
    let format = bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb;
    let mut image = Image::new_target_texture(size.x, size.y, format, None);
    image.data = None;
    image.copy_on_resize = false;
    *target = RenderTarget::Image(bevy::camera::ImageRenderTarget {
        handle: images.add(image),
        scale_factor: window.scale_factor(),
    });
}

fn look(mut walk: ResMut<Walk>, outputs: Query<&EguiFullOutput>) {
    for output in &outputs {
        if let Some(output) = output.0.as_ref() {
            walk.drawn = list(&output.shapes);
        }
    }
}

/// The pointer and the keys, for the interface and for the map under it.
fn act(
    mut walk: ResMut<Walk>,
    mut inputs: Query<&mut EguiInput>,
    mut keyboard: ResMut<ButtonInput<KeyCode>>,
) {
    if walk.held {
        return;
    }
    let frame = walk.frame;
    let mut events = Vec::new();
    match walk.steps.front().cloned() {
        Some(Step::Point(press, spot)) => {
            if frame == 0 {
                let Some(point) = walk.find(&spot) else {
                    return;
                };
                walk.pointer = point;
            }
            let pos = walk.pointer;
            let button = if press == Press::Right {
                egui::PointerButton::Secondary
            } else {
                egui::PointerButton::Primary
            };
            // It moves in from a little way off, as a hand would.
            match frame {
                0 => events.push(egui::Event::PointerMoved(pos + egui::vec2(3., 2.))),
                1 => events.push(egui::Event::PointerMoved(pos)),
                4 | 5 if press != Press::Hover => events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: frame == 4,
                    modifiers: egui::Modifiers::NONE,
                }),
                8 | 9 if press == Press::Twice => events.push(egui::Event::PointerButton {
                    pos,
                    button,
                    pressed: frame == 8,
                    modifiers: egui::Modifiers::NONE,
                }),
                _ => {}
            }
        }
        Some(Step::Away) if frame == 0 => events.push(egui::Event::PointerGone),
        Some(Step::Key(code, key)) if frame < 2 => {
            if frame == 0 {
                keyboard.press(code);
            } else {
                keyboard.release(code);
            }
            events.push(egui::Event::Key {
                key,
                physical_key: None,
                pressed: frame == 0,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            });
        }
        Some(Step::Type(text)) if frame == 0 => events.push(egui::Event::Text(text)),
        Some(Step::Scroll(by)) if frame == 0 => events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0., by),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        }),
        _ => {}
    }
    for mut input in &mut inputs {
        input.events.extend(events.iter().cloned());
    }
}

#[allow(clippy::too_many_arguments)]
fn carry_on(
    mut walk: ResMut<Walk>,
    mut commands: Commands,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut settings: ResMut<crate::settings::Settings>,
    mut session: NonSendMut<crate::session::SimSession>,
    mut selection: ResMut<crate::input::SelectionState>,
    mut camera: Query<(&RenderTarget, &mut Transform), With<MainCamera>>,
    saving: Query<(), With<Capturing>>,
    mut exit: MessageWriter<AppExit>,
) {
    if walk.held {
        return;
    }
    let Some(step) = walk.steps.front().cloned() else {
        if saving.is_empty() {
            exit.write(AppExit::Success);
        }
        return;
    };
    let frame = walk.frame;
    let done = match &step {
        Step::Point(Press::Hover, _) => frame >= 40,
        Step::Point(..) => frame >= 16,
        Step::Away | Step::Key(..) | Step::Type(_) => frame >= 10,
        // The list glides to its place.
        Step::Scroll(_) => frame >= 40,
        Step::Wait(frames) => frame >= *frames,
        Step::Until(words) => walk.find(&Spot::Words(words.clone(), 0)).is_some(),
        Step::Size(width, height) => {
            if let (0, Ok(mut window)) = (frame, windows.single_mut()) {
                window.resolution.set(*width, *height);
            }
            frame >= 20
        }
        Step::Ui(scale) => {
            if frame == 0 {
                settings.ui_scale = *scale;
            }
            frame >= 20
        }
        Step::Select(subject) => {
            if let (0, Some(world), Ok((_, mut place))) =
                (frame, session.current.as_ref(), camera.single_mut())
            {
                let ids = super::hud::select(subject, world);
                let (x, z) = super::hud::focus(&ids, world);
                let middle = crate::iso::grid_to_screen(x, z);
                place.translation = Vec3::new(middle.x, middle.y, place.translation.z);
                selection.select(ids);
            }
            frame >= 60
        }
        Step::Play(seconds) => {
            // A second of the match to a frame, so that the news and the
            // event list see every part of it.
            for _ in 0..session.tick_rate {
                let tick = 1. / session.tick_rate as f32;
                session.advance(tick, 1);
            }
            frame + 1 >= *seconds
        }
        Step::Shot(name) => {
            if frame == 0 {
                let Ok((RenderTarget::Image(target), _)) = camera.single() else {
                    return;
                };
                let path = walk.file(name, "png");
                commands
                    .spawn(Screenshot(RenderTarget::Image(target.clone())))
                    .observe(save_to_disk(path));
                let list = serde_json::to_string(&walk.drawn).expect("a list of what is drawn");
                let _ = std::fs::write(walk.file(name, "json"), list);
            }
            frame >= 3 && saving.is_empty()
        }
    };
    if done {
        walk.steps.pop_front();
        (walk.frame, walk.looked) = (0, 0);
        return;
    }
    // A pointer that hasn't found its words keeps looking for them.
    let looking = match &step {
        Step::Point(_, spot) => frame == 0 && walk.find(spot).is_none(),
        Step::Until(_) => true,
        _ => false,
    };
    if !looking {
        walk.frame += 1;
        return;
    }
    walk.looked += 1;
    if walk.looked > PATIENCE {
        let seen: Vec<&str> = walk.drawn.iter().map(|one| one.words.as_str()).collect();
        panic!("the walk is stuck at {step:?}; on the screen: {seen:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_read_step_by_step() {
        let walk = Walk::new(
            "click Empire & Leader; hover 640,360\nkey KeyG;size 1920x1080 ; shot one",
            "out.png".into(),
            false,
        );
        let steps: Vec<Step> = walk.steps.iter().cloned().collect();
        assert_eq!(
            steps,
            [
                Step::Point(Press::Once, Spot::Words("Empire & Leader".to_owned(), 0)),
                Step::Point(Press::Hover, Spot::At(egui::pos2(640., 360.))),
                Step::Key(KeyCode::KeyG, egui::Key::G),
                Step::Size(1920., 1080.),
                Step::Shot("one".to_owned()),
            ]
        );
        assert_eq!(walk.file("one", "json"), PathBuf::from("out_one.json"));
        assert_eq!(Step::parse("dance"), None);
    }

    #[test]
    fn words_are_found_where_they_can_be_seen_the_topmost_first() {
        let words = |text: &str, at: [f32; 4], cut_to: [f32; 4]| Drawn {
            what: "words",
            at,
            cut_to,
            words: text.to_owned(),
            elided: false,
            rows: Vec::new(),
            size: 12.,
            color: [255; 4],
        };
        let all = [0., 0., 800., 600.];
        let mut walk = Walk::new("", "out.png".into(), false);
        walk.drawn = vec![
            words("Load", [10., 10., 30., 20.], all),
            // Its shadow and itself.
            words("Load", [100., 101., 120., 111.], all),
            words("Load", [100., 100., 120., 110.], all),
            // Scrolled out of sight.
            words("Load", [10., 700., 30., 710.], all),
            words("Load Game", [200., 100., 260., 110.], all),
        ];
        let find = |words: &str, which| walk.find(&Spot::Words(words.to_owned(), which));
        assert_eq!(find("Load", 0), Some(egui::pos2(110., 105.)));
        assert_eq!(find("Load", 1), Some(egui::pos2(20., 15.)));
        assert_eq!(find("Load", 2), None);
        assert_eq!(find("Game", 0), Some(egui::pos2(230., 105.)));
    }
}
