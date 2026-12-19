//! The Save Game and Load Game screens: the list of saved matches, over the
//! pause menu or the play menu (which stop drawing while it is open).
//!
//! The screen only asks: `crate::save_load` writes and reads the saves, and
//! says how it went in [`SaveReport`].

use bevy::ecs::message::MessageWriter;
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};

use super::theme::{self, palette};
use super::PauseMenuState;
use crate::game_state::GameState;
use crate::save_load::{
    ago, clean_name, key_of, now_seconds, store, LoadGameEvent, SaveGameEvent, SaveReport,
    NAME_CHARS,
};

const WIDTH: f32 = 560.0;
const ROW_HEIGHT: f32 = 70.0;
const SAVE_BUTTON: egui::Vec2 = egui::vec2(96.0, 30.0);
const BUTTON_SIZE: egui::Vec2 = egui::vec2(150.0, 38.0);
const BUTTON_GAP: f32 = 12.0;
/// The least height the list is given, however short the window.
const MIN_LIST_HEIGHT: f32 = ROW_HEIGHT + 8.0;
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
            focus_name: true,
            ..Self::default()
        };
    }

    /// Open the list to carry on a saved match.
    pub fn open_to_load(&mut self) {
        *self = Self {
            open: Some(SavesMode::Load),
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
            SavesMode::Save => key_of(&self.name),
        };
        self.listed.iter().find(|save| save.key == key)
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

#[allow(clippy::too_many_arguments)]
pub fn ui_saves_menu(
    mut contexts: EguiContexts,
    mut menu: ResMut<SavesMenu>,
    mut report: ResMut<SaveReport>,
    mut pause_menu: ResMut<PauseMenuState>,
    state: Res<State<GameState>>,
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
    if *state.get() == GameState::GameSetup {
        theme::paint_atlas_backdrop(ctx);
    } else {
        theme::paint_modal_scrim(ctx);
    }

    // What the player asked for this frame, done once the list is drawn.
    let mut save_as: Option<String> = None;
    let mut load: Option<String> = None;
    let mut delete: Option<String> = None;
    let mut close = false;

    // The list scrolls when the window is too short for it, between a
    // heading and buttons that stay put. How tall those are is measured as
    // they are laid out, a frame behind.
    let around_id = egui::Id::new("saves_menu_around_list");
    let around: f32 = ctx.data(|data| data.get_temp(around_id)).unwrap_or(300.0);
    let room = (ctx.viewport_rect().height() - around).max(MIN_LIST_HEIGHT);

    egui::Area::new(egui::Id::new("saves_menu"))
        .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let plaque = theme::plaque_frame().show(ui, |ui| {
                ui.set_width(WIDTH);
                ui.spacing_mut().item_spacing.y = 8.0;
                let (title, subtitle) = match mode {
                    SavesMode::Save => ("Save Game", ""),
                    SavesMode::Load => ("Load Game", "Carry on a saved match"),
                };
                ui.vertical_centered(|ui| theme::paint_heading(ui, title, subtitle));
                ui.add_space(6.0);

                if mode == SavesMode::Save {
                    if let Some(name) = name_row(ui, &mut menu) {
                        // A name that is taken is asked about first.
                        let key = key_of(&name);
                        if menu.listed.iter().any(|save| save.key == key) {
                            menu.asking = Some(Asking::Replace(key));
                        } else {
                            save_as = Some(name);
                        }
                    }
                }
                if let Some(problem) = &menu.problem {
                    note(ui, problem, palette::DANGER);
                }
                if let Some(failed) = &report.load_failed {
                    note(ui, failed.message(), palette::DANGER);
                }

                let list_top = ui.cursor().top();
                if menu.listed.is_empty() {
                    ui.add_space(10.0);
                    ui.vertical_centered(|ui| {
                        note(ui, "No saved matches yet.", palette::PARCHMENT_DIM);
                    });
                    ui.add_space(10.0);
                } else {
                    let chosen = menu.chosen().map(|save| save.key.clone());
                    egui::ScrollArea::vertical()
                        .max_height(room)
                        .show(ui, |ui| {
                            ui.set_width(WIDTH);
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for index in 0..menu.listed.len() {
                                let save = &menu.listed[index];
                                let lit = chosen.as_ref() == Some(&save.key);
                                let row = save_row(ui, save, menu.now, lit);
                                let (key, name) = (save.key.clone(), save.header.name.clone());
                                if row.double_clicked() && mode == SavesMode::Load {
                                    load = Some(key.clone());
                                }
                                if row.clicked() {
                                    menu.asking = None;
                                    report.load_failed = None;
                                    match mode {
                                        SavesMode::Load => menu.picked = Some(key),
                                        // Saving over it: its name, to save
                                        // under or to change.
                                        SavesMode::Save => {
                                            menu.name = name;
                                            menu.problem = None;
                                        }
                                    }
                                }
                            }
                        });
                }
                let list_height = ui.cursor().top() - list_top;

                if cfg!(target_arch = "wasm32") {
                    ui.vertical_centered(|ui| {
                        note(
                            ui,
                            "Saved matches are kept by this browser, for this site.",
                            palette::PARCHMENT_DIM,
                        );
                    });
                }
                ui.add_space(6.0);

                let chosen = menu
                    .chosen()
                    .map(|save| (save.key.clone(), save.header.name.clone()));
                match menu.asking.clone() {
                    Some(Asking::Replace(key)) => {
                        let kept = menu
                            .listed
                            .iter()
                            .find(|save| save.key == key)
                            .map_or_else(|| key.clone(), |save| save.header.name.clone());
                        let question = format!("Replace the save \u{201c}{kept}\u{201d}?");
                        match ask(ui, &question, "Replace", "Cancel") {
                            Some(true) => {
                                // Under the name as typed, which may spell
                                // it another way.
                                save_as = Some(clean_name(&menu.name));
                                menu.asking = None;
                            }
                            Some(false) => menu.asking = None,
                            None => {}
                        }
                    }
                    Some(Asking::Delete(key)) => {
                        let name = menu
                            .listed
                            .iter()
                            .find(|save| save.key == key)
                            .map_or_else(|| key.clone(), |save| save.header.name.clone());
                        let question = format!("Delete the save \u{201c}{name}\u{201d}?");
                        match ask(ui, &question, "Delete", "Keep") {
                            Some(true) => delete = Some(key),
                            Some(false) => menu.asking = None,
                            None => {}
                        }
                    }
                    None => {
                        let picked = chosen.is_some();
                        let mut buttons: Vec<(&str, bool, bool)> = Vec::new();
                        if mode == SavesMode::Load {
                            buttons.push(("Load", picked, true));
                        }
                        buttons.push(("Delete", picked, false));
                        buttons.push(("Back", true, false));
                        match button_row(ui, &buttons) {
                            Some("Load") => load = chosen.map(|(key, _)| key),
                            Some("Delete") => {
                                menu.asking = chosen.map(|(key, _)| Asking::Delete(key));
                            }
                            Some("Back") => close = true,
                            _ => {}
                        }
                    }
                }
                // Everything but the list, and the room the plaque wants
                // above and below it.
                let around = ui.min_rect().height() - list_height + 120.0;
                ui.ctx()
                    .data_mut(|data| data.insert_temp(around_id, around));
            });
            theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
        });

    if let Some(name) = save_as {
        menu.problem = None;
        save_events.write(SaveGameEvent::named(name));
    }
    if let Some(key) = load {
        report.load_failed = None;
        load_events.write(LoadGameEvent { key });
    }
    if let Some(key) = delete {
        store::delete(&key);
        menu.asking = None;
        report.load_failed = None;
        report.changed = report.changed.wrapping_add(1);
    }
    if close {
        report.load_failed = None;
        menu.close();
    }
}

/// The name box and its Save button. Returns the name to save under when
/// the player asks to.
fn name_row(ui: &mut egui::Ui, menu: &mut SavesMenu) -> Option<String> {
    let mut wanted = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.label(
            egui::RichText::new("Name")
                .size(15.0)
                .color(palette::PARCHMENT),
        );
        let width = ui.available_width() - SAVE_BUTTON.x - 10.0;
        let before = menu.name.clone();
        let edit = ui.add_sized(
            egui::vec2(width, SAVE_BUTTON.y),
            egui::TextEdit::singleline(&mut menu.name)
                .char_limit(NAME_CHARS)
                .font(egui::FontId::proportional(15.0)),
        );
        if menu.focus_name {
            edit.request_focus();
            menu.focus_name = false;
        }
        if menu.name != before {
            // Another name: whatever was asked about the old one is moot.
            menu.asking = None;
            menu.problem = None;
        }
        let named = !clean_name(&menu.name).is_empty();
        let entered = edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
        let clicked = theme::atlas_button_primary(ui, "Save", SAVE_BUTTON, named).clicked();
        wanted = named && (clicked || entered);
    });
    wanted.then(|| clean_name(&menu.name))
}

/// Buttons in a row, centred: (label, enabled, primary). Returns the one
/// clicked.
fn button_row<'a>(ui: &mut egui::Ui, buttons: &[(&'a str, bool, bool)]) -> Option<&'a str> {
    let mut clicked = None;
    let count = buttons.len() as f32;
    let width = count * BUTTON_SIZE.x + (count - 1.0).max(0.0) * BUTTON_GAP;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        for &(label, enabled, primary) in buttons {
            let button = if primary {
                theme::atlas_button_primary(ui, label, BUTTON_SIZE, enabled)
            } else {
                theme::atlas_button(ui, label, BUTTON_SIZE, enabled)
            };
            if button.clicked() {
                clicked = Some(label);
            }
        }
    });
    clicked
}

/// A question over its two answers. `Some(true)` for yes.
fn ask(ui: &mut egui::Ui, question: &str, yes: &str, no: &str) -> Option<bool> {
    ui.vertical_centered(|ui| {
        ui.label(
            egui::RichText::new(question)
                .size(15.0)
                .color(palette::GOLD_BRIGHT),
        );
    });
    button_row(ui, &[(yes, true, true), (no, true, false)]).map(|answer| answer == yes)
}

fn note(ui: &mut egui::Ui, text: &str, color: egui::Color32) {
    ui.label(egui::RichText::new(text).size(13.0).color(color));
}

/// One save in the list: its name and when it was saved, whose match it is
/// and how far along, and what it is played on. Clicked to pick it.
fn save_row(ui: &mut egui::Ui, save: &store::Listed, now: u64, lit: bool) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hovered = response.hovered();
    let (fill, border) = match (lit, hovered) {
        (true, _) => (palette::CARD_SELECTED, palette::GOLD_BRIGHT),
        (false, true) => (palette::BUTTON_HOVER, palette::GOLD),
        (false, false) => (palette::BUTTON, palette::GOLD_DIM),
    };
    ui.painter().rect(
        rect,
        2.0,
        fill,
        egui::Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );

    let header = &save.header;
    let inner = rect.shrink2(egui::vec2(14.0, 9.0));
    let small = egui::FontId::proportional(13.0);
    let dim = palette::PARCHMENT_DIM;
    // When it was saved, at the end of the name's line.
    let when = ago(header.saved_at, now);
    let when = theme::wrapped_galley(ui, &when, small.clone(), dim, inner.width(), 1);
    let when_at = egui::pos2(inner.right() - when.size().x, inner.top() + 3.0);
    let name_room = (inner.width() - when.size().x - 14.0).max(0.0);
    let name_color = if lit {
        palette::GOLD_BRIGHT
    } else {
        palette::PARCHMENT
    };
    let name_font = egui::FontId::proportional(16.0);
    let name = theme::wrapped_galley(ui, &header.name, name_font, name_color, name_room, 1);
    let whose = format!("{} \u{b7} {}", header.who(), header.progress());
    let whose = theme::wrapped_galley(ui, &whose, small.clone(), dim, inner.width(), 1);
    let setting = theme::wrapped_galley(ui, &header.setting(), small, dim, inner.width(), 1);

    let painter = ui.painter();
    painter.galley(inner.left_top(), name, name_color);
    painter.galley(when_at, when, dim);
    painter.galley(inner.left_top() + egui::vec2(0.0, 22.0), whose, dim);
    painter.galley(inner.left_top() + egui::vec2(0.0, 38.0), setting, dim);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::save_load::{SaveHeader, FORMAT};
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
}
