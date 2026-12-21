//! The Save Game and Load Game screens: the list of saved matches, over the
//! pause menu or the play menu (which stop drawing while it is open).
//!
//! The screen only asks: `crate::save_load` writes and reads the saves, and
//! says how it went in [`SaveReport`].

mod crown;

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiTextureHandle};

use super::{main_menu::Gallery, PauseMenuState};
use crate::game_state::GameState;
use crate::render::ArtAssets;
use crate::save_load::{
    clean_name, key_of, now_seconds, store, LoadGameEvent, SaveGameEvent, SaveHeader, SaveReport,
};

/// How long the pause menu says a match was saved.
const SAVED_NOTE_SECONDS: f32 = 4.0;

/// What the list of saves is open for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavesMode {
    Save,
    Load,
}

/// Something asked before it is done.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Asking {
    /// Saving under a name that is taken: the save's key.
    Replace(String),
    /// Deleting the save of this key.
    Delete(String),
}

/// Only a confirmed replacement or deletion may leave the menu.
#[derive(Debug, PartialEq, Eq)]
enum Action {
    Save(String),
    Load(String),
    Delete(String),
    Back,
}

/// The Save Game or Load Game screen, while it is open.
#[derive(Resource, Default)]
pub struct SavesMenu {
    open: Option<SavesMode>,
    /// The saves as last read, newest first.
    listed: Vec<store::Listed>,
    /// [`SaveReport::changed`] when they were read: they are read again
    /// when it moves.
    read_at: Option<u32>,
    /// When they were read, for "5 minutes ago".
    now: u64,
    /// A new visit starts at the newest match, even after scrolling last time.
    scroll_to_top: bool,
    /// The save picked to load, by its key.
    picked: Option<String>,
    /// The name typed, when saving.
    name: String,
    /// The name box wants the keyboard: once, when the screen opens.
    focus_name: bool,
    asking: Option<Asking>,
    /// Why the last save could not be written.
    problem: Option<String>,
}

impl SavesMenu {
    /// Open the list to save the match being played.
    pub fn open_to_save(&mut self) {
        *self = Self {
            open: Some(SavesMode::Save),
            scroll_to_top: true,
            focus_name: true,
            ..Self::default()
        };
    }

    /// Open the list to carry on a saved match.
    pub fn open_to_load(&mut self) {
        *self = Self {
            open: Some(SavesMode::Load),
            scroll_to_top: true,
            ..Self::default()
        };
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// The saves, read again: the list as it now is, with a save picked
    /// while there is one to load and a name offered while there is none
    /// typed.
    fn read(&mut self, listed: Vec<store::Listed>, now: u64) {
        // A refreshed list may have a different match under the same name.
        self.asking = None;
        self.listed = listed;
        self.now = now;
        match self.open {
            Some(SavesMode::Save) if self.name.is_empty() => {
                self.name = free_name(&self.listed);
            }
            Some(SavesMode::Load) => {
                let there = |key: &String| self.listed.iter().any(|save| &save.key == key);
                if !self.picked.as_ref().is_some_and(there) {
                    // The newest.
                    self.picked = self.listed.first().map(|save| save.key.clone());
                }
            }
            _ => {}
        }
    }

    /// The save the buttons under the list are about: the one picked to
    /// load, or the one the name typed would replace.
    fn chosen(&self) -> Option<&store::Listed> {
        let key = match self.open? {
            SavesMode::Load => self.picked.clone()?,
            SavesMode::Save if clean_name(&self.name).is_empty() => return None,
            SavesMode::Save => key_of(&self.name),
        };
        self.listed.iter().find(|save| save.key == key)
    }

    fn request_save(&mut self) -> Option<Action> {
        let name = clean_name(&self.name);
        if name.is_empty() {
            return None;
        }
        if let Some(save) = self.chosen() {
            self.asking = Some(Asking::Replace(save.key.clone()));
            None
        } else {
            Some(Action::Save(name))
        }
    }
}

pub fn saves_closed(menu: Res<SavesMenu>) -> bool {
    !menu.is_open()
}

/// Leaving the menu the list is over (a save was picked, or the match
/// resumed) closes it.
pub fn close_saves_menu(mut menu: ResMut<SavesMenu>) {
    if menu.is_open() {
        menu.close();
    }
}

/// The first of "Save 1", "Save 2"… that no save is kept under.
fn free_name(listed: &[store::Listed]) -> String {
    (1..)
        .map(|n| format!("Save {n}"))
        .find(|name| {
            let key = key_of(name);
            listed.iter().all(|save| save.key != key)
        })
        .unwrap_or_default()
}

// A header holds display names, not IDs. Older names with no exact
// match get the standard compass medallion.
fn ruler<'a>(data: &'a sim::EmpireData, header: &SaveHeader) -> Option<&'a shared::LeaderId> {
    let empire = data.empires.values().find(|e| e.name == header.empire)?;
    empire
        .leaders
        .iter()
        .find(|l| l.name == header.leader)
        .map(|l| &l.id)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn ui_saves_menu(
    mut contexts: EguiContexts,
    mut menu: ResMut<SavesMenu>,
    mut report: ResMut<SaveReport>,
    mut pause_menu: ResMut<PauseMenuState>,
    state: Res<State<GameState>>,
    mut gallery: ResMut<Gallery>,
    server: Res<AssetServer>,
    images: Res<Assets<Image>>,
    sprites: Option<Res<ArtAssets>>,
    empires: Res<sim::EmpireData>,
    keyboard: Res<ButtonInput<KeyCode>>,
    mut save_events: MessageWriter<SaveGameEvent>,
    mut load_events: MessageWriter<LoadGameEvent>,
) {
    let Some(mode) = menu.open else {
        return;
    };
    // Saved: back to the pause menu, which says so.
    match report.saved.take() {
        Some(Ok(name)) => {
            pause_menu.save_message = Some((format!("Saved as \u{201c}{name}\u{201d}"), true));
            pause_menu.message_timer = SAVED_NOTE_SECONDS;
            menu.close();
            return;
        }
        Some(Err(why)) => menu.problem = Some(format!("The match could not be saved: {why}.")),
        None => {}
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        // First whatever is being asked, then the screen.
        if menu.asking.take().is_none() {
            report.load_failed = None;
            menu.close();
        }
        return;
    }
    if menu.read_at != Some(report.changed) {
        menu.read_at = Some(report.changed);
        menu.read(store::list(), now_seconds());
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let ctx = ctx.clone();
    if *state.get() == GameState::GameSetup {
        // Hold the setup painting in place. Over pause, keep the match visible.
        gallery.paint(&ctx, &mut contexts, &server, &images, 0.);
    }
    let frame = pause_menu.texture(&mut contexts, &images);
    let action = menu.draw(&ctx, mode, &mut report, frame, |header| {
        let handle = sprites
            .as_ref()?
            .leader_portrait(ruler(&empires, header)?)?;
        images
            .contains(handle.id())
            .then(|| contexts.add_image(EguiTextureHandle::Weak(handle.id())))
    });
    match action {
        Some(Action::Save(name)) => {
            menu.problem = None;
            save_events.write(SaveGameEvent::named(name));
        }
        Some(Action::Load(key)) => {
            report.load_failed = None;
            load_events.write(LoadGameEvent { key });
        }
        Some(Action::Delete(key)) => {
            store::delete(&key);
            report.load_failed = None;
            report.changed = report.changed.wrapping_add(1);
        }
        Some(Action::Back) => {
            report.load_failed = None;
            menu.close();
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_load::FORMAT;
    use bevy_egui::egui::{self, vec2, Event, Modifiers};
    use shared::{AiDifficulty, MapKind};

    fn listed(name: &str) -> store::Listed {
        store::Listed {
            key: key_of(name),
            header: SaveHeader {
                format: FORMAT,
                name: name.to_owned(),
                saved_at: 0,
                version: String::new(),
                empire: String::new(),
                leader: String::new(),
                age: String::new(),
                map: MapKind::Open,
                opponents: 1,
                difficulty: AiDifficulty::Medium,
                played_seconds: 0,
            },
        }
    }

    #[test]
    fn a_new_save_is_offered_the_first_name_not_taken() {
        assert_eq!(free_name(&[]), "Save 1");
        let saves = [
            listed("Save 1"),
            listed("save  2"),
            listed("Before the war"),
        ];
        assert_eq!(free_name(&saves), "Save 3");
        assert_eq!(free_name(&[listed("Save 2")]), "Save 1");
    }

    #[test]
    fn the_list_opens_for_one_thing_and_closes_clean() {
        let mut menu = SavesMenu::default();
        assert!(!menu.is_open());
        menu.open_to_save();
        assert_eq!(menu.open, Some(SavesMode::Save));
        assert!(menu.focus_name);
        menu.name = "Mine".to_owned();
        menu.asking = Some(Asking::Delete("mine".to_owned()));
        // Opened again to load, nothing of the last time is left.
        menu.open_to_load();
        assert_eq!(menu.open, Some(SavesMode::Load));
        assert!(menu.name.is_empty() && menu.asking.is_none() && !menu.focus_name);
        menu.close();
        assert!(!menu.is_open());
    }

    #[test]
    fn loading_picks_the_newest_and_saving_offers_a_name() {
        let saves = vec![listed("Newest"), listed("Older"), listed("Save 1")];

        // To load: the newest is picked, and a pick is kept while its save
        // is there.
        let mut menu = SavesMenu::default();
        menu.open_to_load();
        assert!(menu.chosen().is_none());
        menu.read(saves.clone(), 10);
        assert_eq!(menu.chosen().map(|save| save.key.as_str()), Some("newest"));
        menu.picked = Some("older".to_owned());
        menu.read(saves.clone(), 20);
        assert_eq!(menu.chosen().map(|save| save.key.as_str()), Some("older"));
        // Deleted: the newest again; with none left, nothing.
        menu.read(vec![listed("Newest")], 30);
        assert_eq!(menu.chosen().map(|save| save.key.as_str()), Some("newest"));
        menu.read(Vec::new(), 40);
        assert!(menu.chosen().is_none());

        // To save: a name nobody has, so nothing is replaced until the
        // player types (or clicks) a name that is taken.
        let mut menu = SavesMenu::default();
        menu.open_to_save();
        menu.read(saves.clone(), 10);
        assert_eq!(menu.name, "Save 2");
        assert!(menu.chosen().is_none());
        menu.name = " OLDER ".to_owned();
        assert_eq!(menu.chosen().map(|save| save.key.as_str()), Some("older"));
        // A name typed is left alone when the list is read again.
        menu.read(saves, 20);
        assert_eq!(menu.name, " OLDER ");
    }

    #[test]
    fn portraits_require_both_saved_display_names() {
        let empires = sim::load_empire_data();
        let mut record = listed("Before winter").header;
        record.empire = "Roman Empire".into();
        record.leader = "Julius Caesar".into();
        assert_eq!(
            ruler(&empires, &record),
            Some(&shared::LeaderId::new("julius_caesar"))
        );
        record.empire = "British Empire".into();
        assert!(ruler(&empires, &record).is_none());
    }

    #[test]
    fn a_blank_field_never_targets_a_slot_called_save() {
        let mut menu = SavesMenu::default();
        menu.open_to_save();
        menu.read(vec![listed("Save")], 0);
        menu.name = "  ".into();
        assert!(menu.chosen().is_none());
        assert_eq!(menu.request_save(), None);
        assert!(menu.asking.is_none());
    }

    /// Real menu clicks stop at the intent. No saves on disk are touched.
    struct Screen {
        menu: SavesMenu,
        ctx: egui::Context,
        size: egui::Vec2,
        report: SaveReport,
    }

    impl Screen {
        fn new(mode: SavesMode, size: egui::Vec2) -> Self {
            let mut menu = SavesMenu::default();
            match mode {
                SavesMode::Save => menu.open_to_save(),
                SavesMode::Load => menu.open_to_load(),
            }
            menu.read(vec![listed("Quick Save"), listed("Older")], 240);
            Self {
                menu,
                ctx: default(),
                size,
                report: default(),
            }
        }

        fn frame(&mut self, events: Vec<Event>) -> (Option<Action>, Vec<(String, egui::Pos2)>) {
            let view = egui::Rect::from_min_size(egui::Pos2::ZERO, self.size);
            self.ctx.begin_pass(egui::RawInput {
                screen_rect: Some(view),
                events,
                ..default()
            });
            let action = self.menu.draw(
                &self.ctx,
                self.menu.open.unwrap(),
                &mut self.report,
                None,
                |_| None,
            );
            let output = self.ctx.end_pass();
            let mut labels = Vec::new();
            for shape in &output.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    let center = t.galley.rect.translate(t.pos.to_vec2()).center();
                    if view.contains(center) && shape.clip_rect.contains(center) {
                        labels.push((t.galley.text().to_owned(), center));
                    }
                }
            }
            output.drop_without_applying_deltas();
            (action, labels)
        }

        fn click(&mut self, label: &str) -> Option<Action> {
            self.frame(vec![]);
            let labels = self.frame(vec![]).1;
            let pos = labels
                .iter()
                .find(|(text, _)| text == label)
                .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                .1;
            let click = |pressed| Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Modifiers::NONE,
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            self.frame(vec![click(true)]);
            self.frame(vec![click(false)]).0
        }
    }

    #[test]
    fn replacements_and_deletions_ask_first_at_both_sizes() {
        for size in [vec2(1440., 900.), vec2(320., 385.)] {
            let mut view = Screen::new(SavesMode::Save, size);
            assert_eq!(view.click("Quick Save"), None);
            assert_eq!(view.click("Save"), None);
            assert_eq!(view.menu.asking, Some(Asking::Replace("quick-save".into())));
            let labels = view.frame(vec![]).1;
            assert!(labels.iter().any(|(text, _)| text == "Autosave slot"));
            assert!(labels
                .iter()
                .any(|(text, _)| text.contains("Replace “Quick Save”?")));
            assert_eq!(view.click("Cancel"), None);
            assert!(view.menu.asking.is_none());
            view.menu.name = "  QUICK-save  ".into();
            assert_eq!(view.click("Save"), None);
            assert_eq!(
                view.click("Replace"),
                Some(Action::Save("QUICK-save".into()))
            );
            assert_eq!(view.click("Delete"), None);
            assert_eq!(view.click("Keep"), None);
            assert!(view.menu.asking.is_none());
            assert_eq!(view.click("Delete"), None);
            assert_eq!(
                view.click("Delete"),
                Some(Action::Delete("quick-save".into()))
            );
        }
    }

    #[test]
    fn the_name_starts_focused_and_enter_submits_it() {
        let mut view = Screen::new(SavesMode::Save, vec2(720., 480.));
        view.frame(vec![]);
        view.frame(vec![]);
        let enter = Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(
            view.frame(vec![enter]).0,
            Some(Action::Save("Save 1".into()))
        );
    }

    #[test]
    fn load_uses_the_picked_slot_and_double_click_still_loads() {
        let mut view = Screen::new(SavesMode::Load, vec2(720., 480.));
        view.report.load_failed = Some(crate::save_load::LoadError::Damaged);
        assert_eq!(view.click("Older"), None);
        assert!(view.report.load_failed.is_none());
        assert_eq!(view.click("Load"), Some(Action::Load("older".into())));

        // Loading ends that visit. Start the next with fresh pointer history
        // so egui doesn't count the button press and the pair as a triple click.
        let mut view = Screen::new(SavesMode::Load, vec2(720., 480.));
        assert_eq!(view.click("Quick Save"), None);
        assert_eq!(
            view.click("Quick Save"),
            Some(Action::Load("quick-save".into()))
        );
        view.menu.read(vec![], 0);
        assert_eq!(view.click("Load"), None);
        assert_eq!(view.click("Back"), Some(Action::Back));
    }
}
