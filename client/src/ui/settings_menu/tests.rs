//! Real egui passes with no images loaded, as on the first web visit.
use super::*;
use egui::{Event, Modifiers, Pos2};

struct Screen {
    ctx: egui::Context,
    panel: Panel,
    settings: Settings,
    preview: AudioPreview,
    size: egui::Vec2,
    desktop: bool,
}

impl Screen {
    fn new(desktop: bool) -> Self {
        Self {
            ctx: default(),
            panel: default(),
            settings: default(),
            preview: default(),
            size: vec2(1280., 720.),
            desktop,
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> (bool, egui::FullOutput) {
        self.ctx.begin_pass(egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..default()
        });
        let done = self.panel.show(
            &self.ctx,
            Art::default(),
            &mut self.settings,
            &mut self.preview,
            false,
            self.desktop,
        );
        (done, self.ctx.end_pass())
    }

    fn texts(&mut self) -> Vec<(String, Rect)> {
        self.frame(vec![]).1.drop_without_applying_deltas();
        let out = self.frame(vec![]).1;
        let mut result = Vec::new();
        for clipped in &out.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                result.push((
                    text.galley.text().to_owned(),
                    text.galley.rect.translate(text.pos.to_vec2()),
                ));
            }
        }
        out.drop_without_applying_deltas();
        result
    }

    fn at(&mut self, name: &str) -> Pos2 {
        self.texts()
            .into_iter()
            .find(|(s, _)| s == name)
            .unwrap_or_else(|| panic!("Missing {name} on {:?}", self.panel.page))
            .1
            .center()
    }

    fn click(&mut self, pos: Pos2) -> bool {
        self.frame(vec![Event::PointerMoved(pos)])
            .1
            .drop_without_applying_deltas();
        let click = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![click(true)])
            .1
            .drop_without_applying_deltas();
        let (closed, out) = self.frame(vec![click(false)]);
        out.drop_without_applying_deltas();
        closed
    }

    /// The right edge of the settings, at the usual size.
    fn panel_right(&self) -> f32 {
        (self.size.x + 958.) / 2. - 2.
    }

    fn choose(&mut self, label: &str) -> bool {
        let pos = self.at(label);
        self.click(pos)
    }
}

#[test]
fn all_pages_fit_and_only_desktop_has_update_controls() {
    for desktop in [false, true] {
        let mut view = Screen::new(desktop);
        view.settings.music_volume = 0.356;
        view.settings.pan_speed = 1.017;
        let before = view.settings.clone();
        for page in Page::ALL {
            view.panel.page = page;
            let texts = view.texts();
            let has = |label: &str| texts.iter().any(|(s, _)| s == label);
            assert!(has("Defaults") && has("Done"));
            assert_eq!(has("Fullscreen"), page == Page::Graphics);
            assert_eq!(has("Check for updates"), desktop && page == Page::Privacy);
            if page == Page::Keys {
                // Longer than the window: it scrolls.
                continue;
            }
            let footer = view.at("Done").y - 24.;
            for (s, r) in texts {
                if !matches!(
                    s.as_str(),
                    "Done" | "Defaults" | "Changes save automatically"
                ) {
                    assert!(r.bottom() < footer, "{page:?}: {s} overlaps the footer");
                }
            }
        }
        assert_eq!(
            view.settings, before,
            "Opening a page must not change preferences"
        );
    }
}

#[test]
fn only_desktop_fullscreen_edits_preferences() {
    for desktop in [true, false] {
        let mut view = Screen::new(desktop);
        view.settings.fullscreen = true;
        let label = view.at("Fullscreen");
        view.click(pos2(view.panel_right() - 60., label.y));
        assert_eq!(view.settings.fullscreen, !desktop);
    }
}

#[test]
fn browser_switch_tracks_the_page_even_if_a_request_is_denied() {
    for height in [380., 500.] {
        let ctx = egui::Context::default();
        let id = egui::Id::new("display");
        let area = Rect::from_min_size(Pos2::ZERO, vec2(650., height));
        let draw = |active, enabled, events| {
            ctx.begin_pass(egui::RawInput {
                screen_rect: Some(area),
                events,
                ..default()
            });
            let mut ui = egui::Ui::new(ctx.clone(), id, egui::UiBuilder::new().max_rect(area));
            let mut rows = Rows::new(&mut ui, Art::default(), 1., false, Page::Graphics);
            let clicked = rows.browser_display(active, enabled);
            let switch = ctx.read_response(id.with(("Fullscreen", 0usize))).unwrap();
            drop(ui);
            let out = ctx.end_pass();
            let has = |word| {
                out.shapes.iter().any(
                    |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().contains(word)),
                )
            };
            let state = (has("On"), has("Off"), has("F11"), has("Unavailable"));
            out.drop_without_applying_deltas();
            assert_eq!(state, (active, !active, enabled, !enabled));
            (clicked, switch.rect.center())
        };
        for enabled in [true, false] {
            let (clicked, pos) = draw(false, enabled, vec![]);
            assert!(!clicked);
            let click = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            draw(false, enabled, vec![Event::PointerMoved(pos)]);
            assert!(!draw(false, enabled, vec![click(true)]).0);
            assert_eq!(draw(false, enabled, vec![click(false)]).0, enabled);
            assert!(!draw(false, enabled, vec![]).0);
            assert!(!draw(true, enabled, vec![]).0);
        }
    }
}

#[test]
fn settings_survive_navigation_and_defaults_keep_both_privacy_choices() {
    let mut view = Screen::new(true);
    view.settings.share_usage = false;
    view.settings.match_history = false;
    view.choose("Atlas");
    assert_eq!(view.settings.fog_style, FogStyle::Atlas);
    view.choose("Audio");
    assert_eq!(view.panel.page, Page::Audio);
    let music = view.at("Music");
    view.click(pos2(737., music.y + 8.));
    assert!(view.settings.music_volume < 0.5);
    view.click(pos2(1067., music.y + 8.));
    assert_eq!(view.preview.active(), Some(Sample::Music));
    view.choose("Gameplay");
    assert_eq!(view.preview.active(), None);
    let volume = view.settings.music_volume;
    view.choose("Graphics");
    assert_eq!(view.settings.music_volume, volume);
    assert_eq!(view.settings.fog_style, FogStyle::Atlas);
    view.choose("Defaults");
    assert_eq!(view.settings.fog_style, FogStyle::Clouds);
    assert!(!view.settings.share_usage && !view.settings.match_history);
    assert!(view.choose("Done"));
}

#[test]
fn reduced_motion_can_be_changed_on_desktop_and_web() {
    for desktop in [true, false] {
        let mut view = Screen::new(desktop);
        let label = view.at("Reduce interface motion");
        let switch = pos2(710., label.y);
        let scenery = pos2(view.panel_right() - 60., label.y);
        view.click(scenery);
        assert!(!view.settings.reduce_motion && !view.settings.scenery);
        view.click(scenery);
        assert!(!view.settings.reduce_motion && view.settings.scenery);
        view.click(switch);
        assert!(view.settings.reduce_motion && view.settings.scenery);
        view.choose("Audio");
        view.choose("Graphics");
        view.click(switch);
        assert!(!view.settings.reduce_motion && view.settings.scenery);
    }
}

#[test]
fn hud_layout_can_be_changed_and_reset_in_a_short_window() {
    for (desktop, size) in [(true, vec2(1280., 720.)), (false, vec2(610., 370.))] {
        let mut view = Screen::new(desktop);
        view.size = size;
        view.panel.page = Page::Interface;
        assert_eq!(view.settings.hud_layout, HudLayout::Crown);
        view.choose("Classic");
        assert_eq!(view.settings.hud_layout, HudLayout::Classic);
        view.choose("Crown");
        assert_eq!(view.settings.hud_layout, HudLayout::Crown);
        view.choose("Classic");
        view.choose("Defaults");
        assert_eq!(view.settings.hud_layout, HudLayout::Crown);
    }
}

#[test]
fn footer_remains_reachable_in_short_and_narrow_windows() {
    for size in [vec2(610., 370.), vec2(390., 844.), vec2(1024., 480.)] {
        let mut view = Screen::new(false);
        view.size = size;
        for page in Page::ALL {
            view.panel.page = page;
            let pos = view.at("Done");
            assert!(Rect::from_min_size(Pos2::ZERO, size).contains(pos));
            assert!(view.click(pos));
        }
    }
}

#[test]
fn arrows_wrap_between_sidebar_sections() {
    let mut view = Screen::new(true);
    view.texts();
    for (key, page) in [
        (egui::Key::ArrowUp, Page::Privacy),
        (egui::Key::ArrowDown, Page::Graphics),
        (egui::Key::ArrowDown, Page::Interface),
    ] {
        view.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }])
        .1
        .drop_without_applying_deltas();
        assert_eq!(view.panel.page, page);
    }
}

#[test]
fn fog_choices_fit_a_900_by_600_web_window_at_large_scale() {
    let mut view = Screen::new(false);
    view.size = vec2(900., 600.) / 1.2;
    let fog = view.at("Clouds");
    let footer = view.at("Done");
    assert!(fog.y + 12. < footer.y - 32.);
    view.choose("Shroud");
    assert_eq!(view.settings.fog_style, FogStyle::Shroud);
}

#[test]
fn every_action_is_listed_with_its_key_and_a_clash_is_said_on_both() {
    let mut view = Screen::new(true);
    view.choose("Keys");
    assert_eq!(view.panel.page, Page::Keys);
    let has = |view: &mut Screen, text: &str| view.texts().iter().any(|(s, _)| s == text);
    for text in [
        "Move up",
        "W",
        "Attack-move",
        "Patrol",
        "P",
        "Stop",
        "Explore",
        "Delete units",
        "Delete",
        "Citizen",
        "C",
        "Scout",
        "None",
        "Goals",
        "G",
        "Developer console",
        "~",
        "F3",
    ] {
        assert!(has(&mut view, text), "{text}");
    }
    let before = view.settings.clone();
    // Asked, and left as it is.
    view.choose("P");
    assert!(has(&mut view, "Press a key"));
    let press = |view: &mut Screen, key| {
        view.panel.asking.answer(&mut view.settings.keys, key);
    };
    press(&mut view, KeyCode::Escape);
    assert!(!has(&mut view, "Press a key"));
    assert_eq!(view.settings, before);
    // One it can't have is refused, and it goes on asking.
    view.choose("P");
    press(&mut view, KeyCode::Digit1);
    assert!(has(&mut view, "The numbers are for control groups."));
    press(&mut view, KeyCode::KeyG);
    assert!(!has(&mut view, "P") && !has(&mut view, "Press a key"));
    assert!(has(&mut view, "Same key as Goals.") && has(&mut view, "Same key as Patrol."));
    // Back by the arrow beside it, and all of them by the button.
    let patrol = view.at("Patrol");
    view.click(pos2(view.panel_right() - 32. - 144. - 24., patrol.y + 8.));
    assert_eq!(view.settings, before);
    view.settings
        .keys
        .choose(Action::Stop, KeyCode::KeyX)
        .unwrap();
    view.choose("Reset keys");
    assert_eq!(view.settings, before);
}

#[test]
fn leaving_the_page_stops_asking_and_defaults_put_the_keys_back() {
    let mut view = Screen::new(false);
    view.choose("Keys");
    view.choose("P");
    view.choose("Audio");
    assert!(view.panel.asking.about.is_none());
    view.settings
        .keys
        .choose(Action::Stop, KeyCode::KeyX)
        .unwrap();
    view.choose("Defaults");
    assert!(view.settings.keys.all_usual());
}
