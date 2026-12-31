//! The title screen. Only the gold mark moves between the fixed controls.

mod featured;
mod motion;
mod paintings;

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use egui::{pos2, vec2, Color32, Pos2, Rect, Stroke};
pub(crate) use paintings::{Gallery, Scene};

use super::theme::{self, palette};
use crate::game_state::GameState;

const FOCUS: Color32 = Color32::from_rgb(248, 210, 142);
const UPDATE_BOTTOM: f32 = 31.;
const UPDATE_BUTTON_SIZE: egui::Vec2 = egui::vec2(290.0, 42.0);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(super) enum Action {
    #[default]
    Play,
    QuickBattle,
    Campaign,
    Multiplayer,
    Tutorial,
    Settings,
    Feedback,
    Platform,
    Profile,
}

impl Action {
    const ALL: [Self; 9] = [
        Self::Play,
        Self::QuickBattle,
        Self::Campaign,
        Self::Multiplayer,
        Self::Tutorial,
        Self::Settings,
        Self::Feedback,
        Self::Platform,
        Self::Profile,
    ];

    fn label(self, profile: &str) -> &str {
        match self {
            Self::Play => "Play Game",
            Self::QuickBattle => "Quick Battle",
            Self::Campaign => "Campaign",
            Self::Multiplayer => "Multiplayer",
            Self::Tutorial => "Tutorial",
            Self::Settings => "Settings",
            Self::Feedback => "Feedback",
            Self::Platform if cfg!(target_arch = "wasm32") => "Desktop App",
            Self::Platform => "Exit",
            Self::Profile => profile,
        }
    }

    fn y(self) -> f32 {
        match self {
            Action::Profile => 1002.,
            _ => {
                462. + (self as u8 as f32) * 64.
                    + if matches!(self, Action::Settings | Action::Feedback | Action::Platform) {
                        26.
                    } else {
                        0.
                    }
            }
        }
    }

    fn step(&mut self, by: isize) {
        *self = Self::ALL[(*self as isize + by).rem_euclid(Self::ALL.len() as isize) as usize];
    }
}

pub(super) fn ui_main_menu(
    mut contexts: EguiContexts,
    mut next_state: ResMut<NextState<GameState>>,
    // Only the desktop build quits; the browser has nothing to exit to.
    #[cfg_attr(target_arch = "wasm32", allow(unused_mut))] mut exit: MessageWriter<AppExit>,
    mut settings_menu: ResMut<crate::settings::SettingsMenu>,
    mut setup: ResMut<crate::game_state::GameSetupData>,
    mut featured: featured::Featured,
    mut settings: ResMut<crate::settings::Settings>,
    #[cfg_attr(
        any(not(feature = "native-updater"), target_arch = "wasm32"),
        allow(unused_mut)
    )]
    mut update: ResMut<crate::update::UpdateNotice>,
    keyboard: Res<ButtonInput<KeyCode>>,
    account: Res<crate::account::Account>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    mut gallery: ResMut<Gallery>,
    (mut pause, mut feedback): (
        ResMut<super::PauseMenuState>,
        ResMut<super::feedback::Feedback>,
    ),
    // The choice marked, and the tutorial part marked while its list is up.
    mut marked: Local<(Action, Option<usize>)>,
    time: Res<Time<Real>>,
) {
    let (selected, parts) = &mut *marked;
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let ctx = ctx.clone();
    let screen = ctx.viewport_rect();
    let first_pass = ctx.current_pass_index() == 0;
    let dt = if first_pass {
        time.delta_secs().min(0.1)
    } else {
        0.0
    };
    let interactive = settings.tutorial_offered && parts.is_none();
    if interactive && !settings_menu.open && !feedback.open && first_pass {
        ctx.input(|i| {
            if i.modifiers.is_none() {
                gallery.controls(i);
            }
        });
    }
    let title = gallery.paint(&ctx, &mut contexts, &server, &images, dt);
    // Settings keeps the painting and its clock, but owns all menu input.
    if settings_menu.open {
        return;
    }
    let menu = Layout::new(screen);
    menu.backdrop(&ctx, title);
    // Keep the menu visible for a game-window screenshot, without ever
    // drawing the signed-in address, its tooltip or the update link.
    if feedback.open {
        menu.choices(&ctx, selected, ("Profile", "Match history"), false);
        return;
    }
    let (label, about) = super::profile_screen::profile_label(&account);
    let mut action = menu.choices(&ctx, selected, (&label, &about), interactive);
    if interactive && action.is_none() {
        action = featured.show(
            &ctx,
            &menu,
            &mut contexts,
            &images,
            setup.bypass_change_detection(),
        );
    }
    let mut part = None;
    if !interactive {
        use super::tutorial::{choose, offer, Pick};
        let sheet = pause.texture(&mut contexts, &images);
        let banner = gallery.banner(&mut contexts);
        if let Some(chosen) = parts {
            // Keys are read once a frame, not once a pass.
            let keys = if first_pass { &*keyboard } else { &default() };
            match choose(&ctx, keys, &settings, chosen, sheet, banner) {
                Some(Pick::Part(index)) => part = Some(index),
                Some(Pick::Back) => *parts = None,
                None => {}
            }
        } else {
            match offer(&ctx, &keyboard, sheet, banner) {
                Some(true) => part = Some(0),
                Some(false) => settings.tutorial_offered = true,
                None => {}
            }
        }
    }
    if let Some(part) = part {
        *parts = None;
        action = None;
        start_tutorial(part, &mut setup, &mut settings, &mut next_state);
    }
    match action {
        Some(Action::Play) => {
            setup.quick_battle = false;
            next_state.set(GameState::GameSetup);
        }
        Some(Action::QuickBattle) => {
            if let Some(empires) = featured.empires.as_deref() {
                setup.choose_random_empire(empires);
            }
            setup.quick_battle = true;
            next_state.set(GameState::InGame);
        }
        Some(Action::Campaign) => next_state.set(GameState::Conquest),
        Some(Action::Multiplayer) => {
            setup.quick_battle = false;
            next_state.set(GameState::Multiplayer);
        }
        Some(Action::Tutorial) => {
            // The list's frame, which the menu itself has no use for.
            pause.load(&server);
            *parts = Some(super::tutorial::next_part(&settings));
        }
        Some(Action::Settings) => settings_menu.open = true,
        Some(Action::Feedback) => {
            pause.load(&server);
            feedback.show();
        }
        Some(Action::Profile) => next_state.set(GameState::Profile),
        Some(Action::Platform) => {
            #[cfg(target_arch = "wasm32")]
            {
                let _ = &exit;
                open_downloads();
            }
            #[cfg(not(target_arch = "wasm32"))]
            exit.write(AppExit::Success);
        }
        None => {}
    }

    let painter = ctx.layer_painter(egui::LayerId::background());
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let corner = screen.right_bottom() - vec2(14.0, 9.0);
    for (offset, color) in [(1., Color32::BLACK), (0., palette::PARCHMENT)] {
        painter.text(
            corner + vec2(0., offset),
            egui::Align2::RIGHT_BOTTOM,
            version,
            egui::FontId::proportional(11.0),
            color,
        );
    }

    #[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
    if crate::update::managed::enabled() {
        let idle = interactive && action.is_none();
        if idle {
            if let Some(protocol) =
                ctx.data_mut(|data| data.remove_temp::<u16>(egui::Id::new("multiplayer_update")))
            {
                update.managed.multiplayer(protocol);
            }
            update_controls(&ctx, &mut update.managed, &settings);
        }
        if update.managed.apply(idle) {
            exit.write(AppExit::Success);
        }
        return;
    }

    // A newer version is out (update.rs looks). In the corner, where it is
    // clear of the menu whatever the window's size.
    if let Some((label, about)) = update.offer(&settings) {
        egui::Area::new(egui::Id::new("update_notice"))
            .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20.0, -UPDATE_BOTTOM))
            .show(&ctx, |ui| {
                if crate::ui::play_menu::frame::flow_button(
                    ui,
                    &label,
                    UPDATE_BUTTON_SIZE,
                    true,
                    true,
                )
                .on_hover_text(about)
                .clicked()
                {
                    crate::update::get(ui.ctx());
                }
            });
    }
}

#[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
fn update_controls(
    ctx: &egui::Context,
    updater: &mut crate::update::managed::Updater,
    settings: &crate::settings::Settings,
) {
    use crate::ui::play_menu::frame::flow_button;
    use crate::update::managed::Action as UpdateAction;

    let Some(notice) = updater.notice(settings) else {
        return;
    };
    egui::Area::new(egui::Id::new("update_notice"))
        .anchor(egui::Align2::RIGHT_BOTTOM, vec2(-20., -UPDATE_BOTTOM))
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(palette::HUD)
                .stroke(Stroke::new(1., palette::GOLD_DIM))
                .inner_margin(12)
                .corner_radius(4)
                .show(ui, |ui| {
                    ui.set_width(UPDATE_BUTTON_SIZE.x);
                    if notice.required {
                        ui.colored_label(palette::GOLD_BRIGHT, "Update required for multiplayer");
                    }
                    ui.colored_label(palette::PARCHMENT, notice.message);
                    if notice.manual && ui.link("Open downloads").clicked() {
                        crate::update::get(ctx);
                    }
                    ui.add_space(4.);
                    ui.horizontal(|ui| {
                        if let Some((label, action)) = notice.action {
                            if flow_button(ui, label, vec2(182., 36.), true, true).clicked() {
                                updater.act(action);
                            }
                        }
                        if flow_button(ui, "Later", vec2(94., 36.), false, true).clicked() {
                            updater.act(UpdateAction::Later);
                        }
                    });
                });
        });
}

/// Start the tutorial's match from one of its parts, and never offer it
/// again.
fn start_tutorial(
    part: usize,
    setup: &mut crate::game_state::GameSetupData,
    settings: &mut crate::settings::Settings,
    next_state: &mut NextState<GameState>,
) {
    setup.start_tutorial(part);
    setup.quick_battle = false;
    if !settings.tutorial_offered {
        settings.tutorial_offered = true;
    }
    next_state.set(if part == 0 {
        GameState::InGame
    } else {
        // Its town is built first.
        GameState::Preparing
    });
}

/// Open the website's download section in a new tab. The web game is served
/// from `/play/`, so the landing page is one level up.
#[cfg(target_arch = "wasm32")]
fn open_downloads() {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target("../#download", "_blank");
    }
}

/// Measurements in the 1920 × 1080 composition. Keep the whole column
/// visible when the window is narrower than the painting.
struct Layout {
    rail: Rect,
    scale: f32,
}

impl Layout {
    fn new(screen: Rect) -> Self {
        let scale = (screen.height() / 1080.).min(screen.width() / 510.);
        let size = vec2(509., 1080.) * scale;
        Self {
            rail: Rect::from_center_size(screen.left_center() + vec2(size.x / 2., 0.), size),
            scale,
        }
    }

    fn at(&self, y: f32) -> Pos2 {
        self.rail.center_top() + vec2(0., y * self.scale)
    }

    fn button(&self, item: Action) -> Rect {
        Rect::from_center_size(self.at(item.y()), vec2(432., 64.) * self.scale)
    }

    fn backdrop(&self, ctx: &egui::Context, title: Option<egui::TextureId>) {
        let painter = ctx.layer_painter(egui::LayerId::background());
        let mut shade = ctx.viewport_rect();
        shade.max.x = shade.left() + 576. * self.scale;
        strip(
            &painter,
            shade,
            Color32::from_rgb(6, 12, 19),
            &[(0., 0.23), (0.73, 0.16), (1., 0.)],
        );
        if let Some(texture) = title {
            painter.image(
                texture,
                Rect::from_center_size(self.at(240.), vec2(400., 300.) * self.scale),
                Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
                Color32::WHITE,
            );
        } else {
            painter.text(
                self.at(240.),
                egui::Align2::CENTER_CENTER,
                "Rise of Empires",
                theme::display_font(ctx, 39. * self.scale),
                palette::GOLD_BRIGHT,
            );
        }
        let center = self.at(763.);
        let gold = Color32::from_rgb(199, 160, 98);
        strip(
            &painter,
            Rect::from_center_size(center, vec2(165. * self.scale, self.scale.max(0.7))),
            gold,
            &[
                (0., 0.),
                (0.36, 0.7),
                (0.46, 0.),
                (0.54, 0.),
                (0.64, 0.7),
                (1., 0.),
            ],
        );
        diamond(&painter, center, 5. * self.scale, gold);
    }

    fn choices(
        &self,
        ctx: &egui::Context,
        selected: &mut Action,
        profile: (&str, &str),
        interactive: bool,
    ) -> Option<Action> {
        let mut action = None;
        let pointer_moved = ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let listening = interactive && ctx.current_pass_index() == 0;
        let (step, gallery, enter) = ctx.input(|i| {
            if !listening || !i.modifiers.is_none() {
                return (0, false, false);
            }
            (
                i.key_pressed(egui::Key::ArrowDown) as isize
                    - i.key_pressed(egui::Key::ArrowUp) as isize,
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Enter),
            )
        });
        egui::Area::new(egui::Id::new("main_menu"))
            .movable(false)
            .constrain(false)
            .fixed_pos(self.rail.min)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(self.rail.size());
                // Tab reaches the ruler controls. Arrows still navigate the
                // menu rows and paintings, even after a Tab.
                if step != 0 || gallery {
                    ui.memory_mut(|m| {
                        m.move_focus(egui::FocusDirection::None);
                        if step != 0 {
                            selected.step(step);
                            m.request_focus(ui.id().with(*selected as u8));
                        }
                    });
                }
                let (label, about) = profile;
                let buttons = Action::ALL.map(|item| {
                    let rect = self.button(item);
                    let response = ui
                        .interact(rect, ui.id().with(item as u8), egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if interactive {
                        if (response.hovered() && pointer_moved) || response.gained_focus() {
                            *selected = item;
                        }
                        if response.clicked_by(egui::PointerButton::Primary) {
                            action = Some(item);
                        }
                    }
                    (item, response)
                });
                if enter
                    && ui.memory(|m| {
                        m.focused()
                            .is_none_or(|id| buttons.iter().any(|(_, response)| response.id == id))
                    })
                {
                    action = Some(*selected);
                }
                // Keep the active text, diamonds and input on the selected
                // row even while the gold band is still on its way there.
                let y = if interactive {
                    super::motion::glide(ctx, ui.id().with("focus_band"), selected.y())
                } else {
                    selected.y()
                };
                let band = Rect::from_center_size(self.at(y), self.button(*selected).size());
                self.highlight(ui.painter(), band);
                for (item, response) in buttons {
                    self.choice(ui, item, item.label(label), item == *selected);
                    match item {
                        Action::Tutorial => {
                            response.on_hover_text(
                                "Learn to play: the basics, then an empire and a conquest",
                            );
                        }
                        Action::Profile => {
                            response.on_hover_text(about);
                        }
                        Action::Platform if cfg!(target_arch = "wasm32") => {
                            response.on_hover_text("Download Rise of Empires for Windows or macOS");
                        }
                        _ => {}
                    }
                }
            });

        action
    }

    fn highlight(&self, painter: &egui::Painter, rect: Rect) {
        let s = self.scale;
        let fill = Color32::from_rgb(232, 169, 71);
        strip(
            painter,
            rect,
            fill,
            &[(0., 0.), (0.32, 0.10), (0.5, 0.14), (0.68, 0.10), (1., 0.)],
        );
        for edge in [rect.center_top(), rect.center_bottom()] {
            let line = Rect::from_center_size(edge, vec2(rect.width(), (1.12 * s).max(0.75)));
            strip(
                painter,
                line,
                FOCUS,
                &[(0., 0.), (0.35, 0.62), (0.5, 1.), (0.65, 0.62), (1., 0.)],
            );
        }
    }

    fn choice(&self, ui: &egui::Ui, item: Action, text: &str, active: bool) {
        let rect = self.button(item);
        let painter = ui.painter();
        let s = self.scale;
        let profile = item == Action::Profile;
        let color = if active {
            FOCUS
        } else if profile {
            Color32::from_rgb(225, 201, 158)
        } else {
            Color32::from_rgb(242, 230, 208)
        };
        let size = if profile { 24. } else { 30. } * s * if active { 1.065 } else { 1.0 };
        let icon = if profile { 42. * s } else { 0. };
        let tracking = if profile { 0.09 } else { 0.048 };
        let galley = theme::display_galley_within(
            ui,
            text,
            size,
            size * tracking,
            color,
            rect.width() - icon - 72. * s,
        );
        let position = rect.center() - galley.size() * 0.5 + vec2(icon * 0.5, 0.);
        if profile {
            let center = pos2(position.x - 26. * s, rect.center().y);
            let stroke = Stroke::new((1.65 * s).max(0.8), color);
            painter.circle_stroke(center, 13.5 * s, stroke);
            painter.circle_stroke(center - vec2(0., 3.8 * s), 4. * s, stroke);
            painter.add(egui::Shape::line(
                (-8..=8)
                    .map(|x| {
                        let u = x as f32 / 8.;
                        center + vec2(8.6 * u, 3. + 6. * u * u) * s
                    })
                    .collect(),
                stroke,
            ));
        }
        if active {
            let gap = (galley.size().x + icon) * 0.5 + 22. * s;
            for dx in [-gap, gap] {
                diamond(painter, rect.center() + vec2(dx, 0.), 5.8 * s, FOCUS);
            }
        }
        painter.galley_with_override_text_color(
            position + vec2(0., 2.2 * s),
            galley.clone(),
            Color32::from_black_alpha(180),
        );
        painter.galley(position, galley, color);
    }
}

fn diamond(painter: &egui::Painter, center: Pos2, radius: f32, color: Color32) {
    let x = vec2(radius, 0.);
    let y = vec2(0., radius);
    painter.add(egui::Shape::convex_polygon(
        vec![center - y, center + x, center + y, center - x],
        color,
        Stroke::NONE,
    ));
}

/// Interpolate opacity across a horizontal wash or hairline.
fn strip(painter: &egui::Painter, rect: Rect, color: Color32, stops: &[(f32, f32)]) {
    let mut mesh = egui::Mesh::default();
    for (i, &(t, alpha)) in stops.iter().enumerate() {
        let x = rect.left() + rect.width() * t;
        let tint = color.gamma_multiply(alpha);
        mesh.colored_vertex(pos2(x, rect.top()), tint);
        mesh.colored_vertex(pos2(x, rect.bottom()), tint);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(
        ctx: &egui::Context,
        menu: &Layout,
        selected: &mut Action,
        event: egui::Event,
        interactive: bool,
    ) -> Option<Action> {
        ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
            events: vec![event],
            ..default()
        });
        let action = menu.choices(ctx, selected, ("Profile", "Match history"), interactive);
        ctx.end_pass().drop_without_applying_deltas();
        action
    }

    #[test]
    fn all_controls_are_independent_click_targets() {
        let ctx = egui::Context::default();
        let menu = Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)));
        let mut selected = Action::Play;
        for item in Action::ALL {
            let pos = menu.button(item).center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers::NONE,
            };
            for event in [
                egui::Event::PointerMoved(pos),
                egui::Event::PointerMoved(pos),
                button(true),
            ] {
                assert_eq!(frame(&ctx, &menu, &mut selected, event, true), None);
            }
            assert_eq!(
                frame(&ctx, &menu, &mut selected, button(false), true),
                Some(item)
            );
        }
    }

    #[test]
    fn the_band_redirects_in_place_but_enter_uses_the_live_row() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1920., 1080.));
        let menu = Layout::new(screen);
        let mut selected = Action::Play;
        let mut frame = |ms: u32, key: Option<egui::Key>, interactive| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(ms) / 1000.),
                events: key
                    .into_iter()
                    .map(|key| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    })
                    .collect(),
                ..default()
            });
            let action = menu.choices(&ctx, &mut selected, ("Profile", ""), interactive);
            let out = ctx.end_pass();
            let center = out.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.calc_bounds().size() == vec2(432., 64.) => {
                    Some(mesh.calc_bounds().center().y)
                }
                _ => None,
            });
            out.drop_without_applying_deltas();
            (action, center)
        };
        use egui::Key::{ArrowDown, ArrowUp, Enter};
        frame(0, None, true); // area sizing
        assert_eq!(frame(1, None, true).1, Some(Action::Play.y()));
        assert_eq!(frame(10, Some(ArrowDown), true).1, Some(Action::Play.y()));
        let moving = frame(52, None, true).1.unwrap();
        assert!(moving > Action::Play.y() && moving < Action::QuickBattle.y());
        assert_eq!(frame(52, Some(ArrowDown), true).1, Some(moving));
        assert_eq!(frame(60, Some(Enter), true).0, Some(Action::Campaign));
        assert_eq!(frame(222, None, true).1, Some(Action::Campaign.y()));
        frame(230, Some(ArrowUp), true);
        frame(231, None, false); // a tutorial modal interrupts the transition
        assert_eq!(frame(232, None, true).1, Some(Action::QuickBattle.y()));
        super::super::motion::set_reduced(&ctx, true);
        assert_eq!(frame(240, Some(ArrowUp), true).1, Some(Action::Play.y()));
    }

    #[test]
    fn a_later_part_has_its_town_built_before_its_match_begins() {
        let mut settings = crate::settings::Settings::default();
        let mut way_in = |part| {
            let (mut setup, mut next) = (default(), NextState::default());
            start_tutorial(part, &mut setup, &mut settings, &mut next);
            assert_eq!(setup.tutorial_part, part);
            next
        };
        assert!(matches!(way_in(0), NextState::Pending(GameState::InGame)));
        assert!(matches!(
            way_in(1),
            NextState::Pending(GameState::Preparing)
        ));
        assert!(settings.tutorial_offered);
    }

    #[test]
    fn keyboard_navigation_wraps_and_the_tutorial_has_priority() {
        let ctx = egui::Context::default();
        let menu = Layout::new(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.)));
        let mut selected = Action::Play;
        let mut key = |key, interactive| {
            frame(
                &ctx,
                &menu,
                &mut selected,
                egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
                interactive,
            )
        };
        assert_eq!(key(egui::Key::Enter, false), None);
        assert_eq!(key(egui::Key::ArrowUp, true), None);
        assert_eq!(key(egui::Key::Enter, true), Some(Action::Profile));
        assert_eq!(key(egui::Key::ArrowDown, true), None);
        assert_eq!(key(egui::Key::Enter, true), Some(Action::Play));
    }
}
