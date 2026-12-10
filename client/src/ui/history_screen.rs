//! The History screen (`GameState::History`): the matches the player's
//! account holds, as the game's server keeps them (`docs/accounts-plan.md`).
//! At the top the summary, multiplayer and single-player apart; under it
//! the list, newest first, every match or one kind, a page at a time; and a
//! match opened from it: its results table and graphs (`graphs.rs`).
//!
//! Everything on it comes from the server through the account's key, and
//! nothing else in the game waits on it.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use protocol::history::{
    difficulty_from_label, entry_path, map_from_label, replay_path, victory_from_label, DeviceKey,
    Ending, Entry, HistoryPage, Kind, MatchDetail, MatchId, Outcome, PlayerResult, Totals,
    HISTORY_PATH,
};
use protocol::replay::{Replay, ReplayError};

use super::account_panel::{account_label, invite_to_sign_in, AccountPanel, SIGN_IN_WHY};
use super::graphs::{self, Line};
use super::theme::{self, palette};
use crate::account::{Account, Standing};
use crate::game_state::GameState;
use crate::http::{Method, Pending, UNREACHABLE};

/// Seconds between asking again for a match the server may not have yet:
/// the one just played, whose report may still be on its way.
const RETRY_SECONDS: f32 = 2.0;
/// How many times it is asked for.
const RETRIES: u8 = 10;
/// Within this, a match's date reads as how long ago it was.
const RECENT_SECONDS: u64 = 7 * 86_400;
const BUTTON: egui::Vec2 = egui::vec2(150.0, 34.0);
const ROW_HEIGHT: f32 = 52.0;
const CHART_HEIGHT: f32 = 190.0;

/// Something asked of the server.
#[derive(Default)]
enum Fetch<T> {
    #[default]
    Idle,
    Asking(Pending),
    Got(T),
    /// Refused, or no answer: in the server's words, or ours.
    Failed {
        why: String,
        status: u16,
    },
}

impl<T: serde::de::DeserializeOwned> Fetch<T> {
    /// Take in the answer, if it has come.
    fn hear(&mut self) {
        let Fetch::Asking(pending) = self else {
            return;
        };
        let Some(outcome) = pending.take() else {
            return;
        };
        *self = match outcome {
            Ok(answer) if answer.ok() => match answer.json::<T>() {
                Some(value) => Fetch::Got(value),
                None => Fetch::Failed {
                    why: "The server's answer could not be read.".to_owned(),
                    status: answer.status,
                },
            },
            Ok(answer) => Fetch::Failed {
                why: answer.refusal().message,
                status: answer.status,
            },
            Err(why) => Fetch::Failed { why, status: 0 },
        };
    }
}

/// A match opened from the list.
struct Opened {
    id: MatchId,
    fetch: Fetch<MatchDetail>,
    /// Times left to ask again should the server not have it yet.
    retries: u8,
    wait: f32,
    /// Its replay, asked for to watch: on its way, or why it can't be.
    replay: Option<Result<Pending, String>>,
}

impl Opened {
    fn new(id: MatchId, retries: u8) -> Self {
        Self {
            id,
            fetch: Fetch::Idle,
            retries,
            wait: 0.0,
            replay: None,
        }
    }
}

/// What watching `detail`'s match needs besides its replay: who played,
/// as the history has them, and whose history it is.
fn watch(replay: Replay, detail: &MatchDetail) -> crate::replay::Watch {
    let humans = detail
        .players
        .iter()
        .filter(|player| player.human)
        .map(|player| protocol::SeatInfo {
            player: shared::PlayerId(player.player),
            name: player.name.clone(),
            choice: protocol::SeatChoice {
                empire: Some(shared::EmpireId::new(&player.empire)),
                leader: Some(shared::LeaderId::new(&player.leader)),
                colour: player.colour,
            },
            connected: true,
        })
        .collect();
    let viewer = detail
        .players
        .iter()
        .find(|player| player.you)
        .map_or(shared::PlayerId::PLAYER_1, |player| {
            shared::PlayerId(player.player)
        });
    crate::replay::Watch {
        replay,
        humans,
        viewer,
        entry: detail.entry.id,
    }
}

/// Why a replay fetched can't be watched, or the replay.
fn read_replay(bytes: &[u8]) -> Result<Replay, String> {
    match Replay::from_bytes(bytes) {
        Ok(replay) if replay.is_sound() => Ok(replay),
        Err(ReplayError::OtherVersion(_)) => Err("This replay was recorded by another version \
             of the game, which this one can't play. A replay plays only until an update \
             changes the game."
            .to_owned()),
        Ok(_) | Err(_) => Err("The replay could not be read.".to_owned()),
    }
}

/// The History screen.
#[derive(Resource, Default)]
pub struct HistoryScreen {
    /// One kind of match, or every match.
    filter: Option<Kind>,
    /// How many of the newest entries the page shown skips.
    offset: usize,
    list: Fetch<HistoryPage>,
    /// Whose list it is: it is asked for again when the account changes.
    asked_for: Option<(DeviceKey, Option<String>)>,
    opened: Option<Opened>,
    /// The end-of-match screen's Results: the match to open once the main
    /// menu, which the match is left for, passes the player on.
    after_match: Option<MatchId>,
    /// The ages' names, by their place from 1.
    ages: Vec<String>,
}

impl HistoryScreen {
    /// Leave the match for this one's entry (the end-of-match screen).
    pub fn open_after_match(&mut self, id: MatchId) {
        self.after_match = Some(id);
    }

    fn ask_list(&mut self, account: &Account) {
        let mut path = format!("{HISTORY_PATH}?offset={}", self.offset);
        if let Some(kind) = self.filter {
            path.push_str("&kind=");
            path.push_str(kind.label());
        }
        self.list = Fetch::Asking(account.request(Method::Get, &path, None));
        self.asked_for = Some((*account.key(), account.email().map(str::to_owned)));
    }
}

/// Whether the main menu shows: not for the moment a match left for its
/// Results passes through it.
pub fn not_heading_to_history(screen: Res<HistoryScreen>) -> bool {
    screen.after_match.is_none()
}

/// The main menu, entered from a match's Results: on to the History.
pub fn go_on_to_history(screen: Res<HistoryScreen>, mut next_state: ResMut<NextState<GameState>>) {
    if screen.after_match.is_some() {
        next_state.set(GameState::History);
    }
}

pub fn open_history_screen(mut screen: ResMut<HistoryScreen>, account: Res<Account>) {
    let after_match = screen.after_match.take();
    let mut ages: Vec<(u32, String)> = sim::GameData::embedded()
        .tech_tree
        .ages
        .into_iter()
        .map(|age| (age.order, age.name))
        .collect();
    ages.sort();
    *screen = HistoryScreen {
        ages: ages.into_iter().map(|(_, name)| name).collect(),
        opened: after_match.map(|id| Opened::new(id, RETRIES)),
        ..HistoryScreen::default()
    };
    screen.ask_list(&account);
}

/// Let what the screen asked go: nothing waits on it once it is shut.
pub fn close_history_screen(mut screen: ResMut<HistoryScreen>) {
    let after_match = screen.after_match.take();
    *screen = HistoryScreen {
        after_match,
        ..HistoryScreen::default()
    };
}

#[allow(clippy::too_many_arguments)]
pub fn ui_history_screen(
    mut contexts: EguiContexts,
    mut screen: ResMut<HistoryScreen>,
    mut account: ResMut<Account>,
    mut panel: ResMut<AccountPanel>,
    mut next_state: ResMut<NextState<GameState>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    empires: Option<Res<sim::EmpireData>>,
    mut replays: ResMut<crate::replay::PendingReplay>,
) {
    let screen = &mut *screen;
    screen.list.hear();
    // Signed in or out from the Account panel: another history.
    let now_for = (*account.key(), account.email().map(str::to_owned));
    if screen.asked_for.as_ref() != Some(&now_for) && !panel.is_open() {
        screen.offset = 0;
        screen.opened = None;
        screen.ask_list(&account);
    }
    if let Some(opened) = screen.opened.as_mut() {
        opened.fetch.hear();
        // Not there yet: the match just played may still be on its way.
        if let Fetch::Failed { status: 404, .. } = opened.fetch {
            if opened.retries > 0 {
                opened.wait -= time.delta_secs();
                if opened.wait <= 0.0 {
                    opened.retries -= 1;
                    opened.wait = RETRY_SECONDS;
                    opened.fetch = Fetch::Idle;
                }
            }
        }
        if matches!(opened.fetch, Fetch::Idle) {
            let pending = account.request(Method::Get, &entry_path(opened.id), None);
            opened.fetch = Fetch::Asking(pending);
        }
        // The replay asked for has come: into the match to watch it.
        let arrived = match &opened.replay {
            Some(Ok(pending)) => pending.take(),
            _ => None,
        };
        if let Some(outcome) = arrived {
            let read = match outcome {
                Ok(answer) if answer.ok() => read_replay(&answer.body),
                Ok(answer) => Err(answer.refusal().message),
                Err(why) => Err(why),
            };
            match (read, &opened.fetch) {
                (Ok(replay), Fetch::Got(detail)) => {
                    replays.0 = Some(watch(replay, detail));
                    opened.replay = None;
                    next_state.set(GameState::InGame);
                }
                (Ok(_), _) => opened.replay = None,
                (Err(why), _) => opened.replay = Some(Err(why)),
            }
        }
    }
    if keyboard.just_pressed(KeyCode::Escape) && !panel.is_open() {
        if screen.opened.is_some() {
            screen.opened = None;
        } else {
            next_state.set(GameState::MainMenu);
        }
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);
    account_chip(ctx, &mut account, &mut panel);
    let ages = screen.ages.clone();
    let names = Names {
        empires: empires.as_deref(),
        ages: &ages,
    };
    let screen_rect = ctx.screen_rect();
    let width = (screen_rect.width() - 60.0).clamp(320.0, 1000.0);
    let height = (screen_rect.height() - 60.0).max(300.0);
    let mut back = Back::Stay;
    {
        let shown: &HistoryScreen = screen;
        egui::Area::new(egui::Id::new("history_screen"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let plaque = theme::plaque_frame()
                    .inner_margin(egui::Margin::symmetric(24, 18))
                    .show(ui, |ui| {
                        ui.set_width(width - 48.0);
                        ui.set_max_height(height - 36.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.vertical_centered(|ui| {
                            theme::paint_heading(ui, "History", &subtitle(&account));
                        });
                        // A guest's list is kept on this copy alone: they
                        // are asked to sign in, over it.
                        if shown.opened.is_none() && account.suggest_sign_in() {
                            invite_to_sign_in(ui, &mut account, &mut panel);
                        }
                        ui.add_space(4.0);
                        back = if shown.opened.is_some() {
                            entry_view(ui, shown, &names)
                        } else {
                            list_view(ui, shown, &account, &names)
                        };
                    });
                theme::paint_plaque_ornaments(ui.painter(), plaque.response.rect);
            });
    }
    match back {
        Back::Stay => {}
        Back::ToList => screen.opened = None,
        Back::ToMenu => next_state.set(GameState::MainMenu),
        Back::Open(id) => screen.opened = Some(Opened::new(id, 0)),
        Back::Watch => {
            if let Some(opened) = screen.opened.as_mut() {
                let pending = account.request(Method::Get, &replay_path(opened.id), None);
                opened.replay = Some(Ok(pending));
            }
        }
        Back::Page(offset) => {
            screen.offset = offset;
            screen.ask_list(&account);
        }
        Back::Filter(filter) => {
            screen.filter = filter;
            screen.offset = 0;
            screen.ask_list(&account);
        }
        Back::Retry => screen.ask_list(&account),
    }
}

/// What the player did on the screen.
enum Back {
    Stay,
    ToList,
    ToMenu,
    Open(MatchId),
    Page(usize),
    Filter(Option<Kind>),
    Retry,
    /// Fetch the opened match's replay, to watch it.
    Watch,
}

/// What names empires, leaders and ages.
struct Names<'a> {
    empires: Option<&'a sim::EmpireData>,
    ages: &'a [String],
}

impl Names<'_> {
    /// An empire's name; a dash for a player who led none (a lobby lets
    /// the host start before everyone has chosen).
    fn empire(&self, id: &str) -> String {
        if id.is_empty() {
            return "–".to_owned();
        }
        self.empires
            .and_then(|empires| empires.get_empire(&shared::EmpireId::new(id)))
            .map_or_else(|| id.to_owned(), |empire| empire.name.clone())
    }

    fn leader(&self, id: &str) -> String {
        if id.is_empty() {
            return "–".to_owned();
        }
        self.empires
            .and_then(|empires| empires.get_leader(&shared::LeaderId::new(id)))
            .map_or_else(|| id.to_owned(), |(_, leader)| leader.name.clone())
    }

    /// "British Empire under Elizabeth I", as far as the player chose.
    fn ruled(&self, empire: &str, leader: &str) -> String {
        match (empire.is_empty(), leader.is_empty()) {
            (true, _) => "No empire".to_owned(),
            (false, true) => self.empire(empire),
            (false, false) => format!("{} under {}", self.empire(empire), self.leader(leader)),
        }
    }

    fn age(&self, age: u8) -> String {
        usize::from(age)
            .checked_sub(1)
            .and_then(|index| self.ages.get(index))
            .cloned()
            .unwrap_or_else(|| "–".to_owned())
    }
}

fn subtitle(account: &Account) -> String {
    match account.email() {
        Some(email) => format!("Every match you played, kept to {email}"),
        None => "Every match played on this copy of the game".to_owned(),
    }
}

/// The account in the top right corner: opens the Account panel.
pub fn account_chip(ctx: &egui::Context, account: &mut Account, panel: &mut AccountPanel) {
    // Clear of the button that leaves the browser's full screen.
    let right = 18.0 + super::fullscreen::corner_room();
    egui::Area::new(egui::Id::new("account_chip"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-right, 16.0))
        .show(ctx, |ui| {
            let full = account_label(account);
            let label = chip_words(&full);
            // Measured in the button's own lettering.
            let height = 32.0_f32;
            let text_size = (height * 0.41).clamp(13.0, 24.0);
            let text_width =
                theme::display_galley(ui, &label, text_size, text_size * 0.1, palette::PARCHMENT)
                    .size()
                    .x;
            let size = egui::vec2((text_width + 40.0).clamp(110.0, 400.0), height);
            let about = if account.suggest_sign_in() {
                SIGN_IN_WHY.to_owned()
            } else if label == full {
                "Your account: sign in, download or delete your data".to_owned()
            } else {
                format!("{full}: your account")
            };
            if theme::atlas_button(ui, &label, size, !panel.is_open())
                .on_hover_text(about)
                .clicked()
            {
                panel.open(account);
            }
        });
}

/// The longest the corner's chip writes an address out.
const CHIP_CHARS: usize = 28;

/// What the chip says: the account's name, a long one cut short.
fn chip_words(label: &str) -> String {
    if label.chars().count() <= CHIP_CHARS {
        return label.to_owned();
    }
    let kept: String = label.chars().take(CHIP_CHARS - 1).collect();
    format!("{kept}…")
}

fn list_view(ui: &mut egui::Ui, screen: &HistoryScreen, account: &Account, names: &Names) -> Back {
    let mut back = Back::Stay;
    // Nothing to show at all: the server is out of reach or keeps none.
    let failed = match (&screen.list, &account.standing) {
        (_, Standing::Off) => Some("The game's server isn't keeping match histories right now."),
        (Fetch::Failed { status: 0, .. }, _) => Some(UNREACHABLE),
        _ => None,
    };
    if let Some(why) = failed {
        ui.add_space(30.0);
        ui.vertical_centered(|ui| {
            say(ui, why, palette::PARCHMENT);
            ui.add_space(10.0);
            if theme::atlas_button(ui, "Try again", BUTTON, true).clicked() {
                back = Back::Retry;
            }
        });
        ui.add_space(30.0);
        return bottom_row(ui, back, None, false);
    }

    let page = match &screen.list {
        Fetch::Got(page) => Some(page),
        _ => None,
    };
    if let Some(page) = page {
        ui.columns(2, |columns| {
            totals(
                &mut columns[0],
                "Multiplayer",
                &page.summary.multiplayer,
                names,
            );
            totals(
                &mut columns[1],
                "Single-player",
                &page.summary.single,
                names,
            );
        });
    }
    ui.add_space(2.0);
    // The filter.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (word, filter) in [
            ("All matches", None),
            ("Multiplayer", Some(Kind::Multiplayer)),
            ("Single-player", Some(Kind::Single)),
        ] {
            let lit = screen.filter == filter;
            let text = egui::RichText::new(word).size(14.0).color(if lit {
                palette::GOLD_BRIGHT
            } else {
                palette::PARCHMENT_DIM
            });
            if ui.selectable_label(lit, text).clicked() && !lit {
                back = Back::Filter(filter);
            }
        }
    });
    theme::paint_divider(ui, ui.available_width());

    let rows_height = (ui.available_height() - 60.0).max(ROW_HEIGHT * 2.0);
    match &screen.list {
        Fetch::Idle | Fetch::Asking(_) => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| say(ui, "Asking the server…", palette::PARCHMENT_DIM));
            ui.add_space(rows_height - 40.0);
        }
        Fetch::Failed { why, .. } => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| say(ui, why, palette::DANGER));
            ui.add_space(rows_height - 40.0);
        }
        Fetch::Got(page) if page.entries.is_empty() => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                say(
                    ui,
                    if screen.offset > 0 {
                        "No older matches."
                    } else {
                        "No matches yet. Multiplayer matches on the game's server are kept \
                         here, and single-player ones that last two minutes or are won or \
                         lost."
                    },
                    palette::PARCHMENT_DIM,
                );
            });
            ui.add_space(rows_height - 40.0);
        }
        Fetch::Got(page) => {
            let now = crate::save_load::now_seconds();
            egui::ScrollArea::vertical()
                .max_height(rows_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    for entry in &page.entries {
                        if entry_row(ui, entry, now, names).clicked() {
                            back = Back::Open(entry.id);
                        }
                    }
                });
        }
    }
    let more = page.is_some_and(|page| page.more);
    let paging = page.map(|page| (screen.offset, page.entries.len(), more));
    bottom_row(ui, back, paging, true)
}

/// The buttons under the list: newer and older pages, and the way back.
fn bottom_row(
    ui: &mut egui::Ui,
    mut back: Back,
    paging: Option<(usize, usize, bool)>,
    list: bool,
) -> Back {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if theme::atlas_button(ui, "Main Menu", BUTTON, true).clicked() {
            back = Back::ToMenu;
        }
        if !list {
            return;
        }
        let Some((offset, shown, more)) = paging else {
            return;
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if theme::atlas_button(ui, "Older", BUTTON, more).clicked() {
                back = Back::Page(offset + shown);
            }
            let page = protocol::history::PAGE_ENTRIES;
            if theme::atlas_button(ui, "Newer", BUTTON, offset > 0).clicked() {
                back = Back::Page(offset.saturating_sub(page));
            }
        });
    });
    back
}

/// One kind of match's totals.
fn totals(ui: &mut egui::Ui, title: &str, totals: &Totals, names: &Names) {
    egui::Frame::new()
        .fill(egui::Color32::from_black_alpha(60))
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(egui::RichText::new(title).size(15.0).color(palette::GOLD));
            let mut line = format!(
                "{} · {} · {} played",
                count(totals.matches, "match", "matches"),
                count(totals.wins, "win", "wins"),
                duration(totals.seconds)
            );
            if let Some(empire) = totals.empire.as_ref().filter(|empire| !empire.is_empty()) {
                line.push_str(&format!(" · most often {}", names.empire(empire)));
            }
            ui.label(
                egui::RichText::new(line)
                    .size(13.5)
                    .color(palette::PARCHMENT),
            );
        });
}

/// One match in the list; clicked to open it.
fn entry_row(ui: &mut egui::Ui, entry: &Entry, now: u64, names: &Names) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ROW_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter_at(rect);
    let fill = if response.hovered() {
        palette::BUTTON_HOVER
    } else {
        egui::Color32::from_black_alpha(50)
    };
    painter.rect_filled(rect, 4.0, fill);
    let (word, colour) = outcome_words(entry.outcome, entry.resigned, entry.ending);
    let left = rect.left() + 12.0;
    let top = rect.top() + 7.0;
    let bottom = rect.bottom() - 7.0;
    painter.text(
        egui::pos2(left, top),
        egui::Align2::LEFT_TOP,
        word,
        egui::FontId::proportional(16.0),
        colour,
    );
    painter.text(
        egui::pos2(left, bottom),
        egui::Align2::LEFT_BOTTOM,
        when(entry.started_at, now),
        egui::FontId::proportional(12.0),
        palette::PARCHMENT_DIM,
    );
    let middle = left + 120.0;
    painter.text(
        egui::pos2(middle, top),
        egui::Align2::LEFT_TOP,
        setting(entry),
        egui::FontId::proportional(14.5),
        palette::PARCHMENT,
    );
    let kind = match entry.kind {
        Kind::Multiplayer => "Multiplayer",
        Kind::Single => "Single-player",
    };
    painter.text(
        egui::pos2(middle, bottom),
        egui::Align2::LEFT_BOTTOM,
        format!("{kind} · {}", graphs::clock(entry.seconds)),
        egui::FontId::proportional(12.0),
        palette::PARCHMENT_DIM,
    );
    let right = rect.left() + rect.width() * 0.52;
    painter.text(
        egui::pos2(right, top),
        egui::Align2::LEFT_TOP,
        names.ruled(&entry.empire, &entry.leader),
        egui::FontId::proportional(14.5),
        palette::PARCHMENT,
    );
    let rivals: Vec<String> = entry
        .rivals
        .iter()
        .map(|rival| {
            if rival.human {
                rival.name.clone()
            } else {
                format!("{} (computer)", names.empire(&rival.empire))
            }
        })
        .collect();
    let rivals = if rivals.is_empty() {
        String::new()
    } else {
        format!("against {}", rivals.join(", "))
    };
    let galley = painter.layout(
        rivals,
        egui::FontId::proportional(12.0),
        palette::PARCHMENT_DIM,
        rect.right() - right - 12.0,
    );
    painter.galley(
        egui::pos2(right, bottom - galley.size().y.min(15.0)),
        galley,
        palette::PARCHMENT_DIM,
    );
    response.on_hover_cursor(egui::CursorIcon::Default)
}

/// The match opened: its results and graphs.
fn entry_view(ui: &mut egui::Ui, screen: &HistoryScreen, names: &Names) -> Back {
    let mut back = Back::Stay;
    let Some(opened) = &screen.opened else {
        return Back::ToList;
    };
    let detail = match &opened.fetch {
        Fetch::Got(detail) => Some(detail),
        Fetch::Failed { status: 404, .. } if opened.retries > 0 => {
            centred_note(
                ui,
                "Waiting for the server to keep this match…",
                palette::PARCHMENT_DIM,
            );
            None
        }
        Fetch::Failed { status: 404, .. } => {
            centred_note(
                ui,
                "This match isn't in your history. A single-player match is kept if it \
                 lasted two minutes or was won or lost, while Match history is on in the \
                 settings.",
                palette::PARCHMENT,
            );
            None
        }
        Fetch::Failed { why, .. } => {
            centred_note(ui, why, palette::DANGER);
            None
        }
        Fetch::Idle | Fetch::Asking(_) => {
            centred_note(ui, "Asking the server…", palette::PARCHMENT_DIM);
            None
        }
    };
    if let Some(detail) = detail {
        let height = (ui.available_height() - 50.0).max(200.0);
        egui::ScrollArea::vertical()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| match_detail(ui, detail, names));
    }
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if theme::atlas_button(ui, "Back", BUTTON, true).clicked() {
            back = Back::ToList;
        }
        // A multiplayer match's replay, while it is kept.
        let Some(bytes) = detail.and_then(|detail| detail.replay_bytes) else {
            return;
        };
        let fetching = matches!(opened.replay, Some(Ok(_)));
        let word = if fetching {
            "Fetching…"
        } else {
            "Watch replay"
        };
        if theme::atlas_button_primary(ui, word, BUTTON, !fetching)
            .on_hover_text(format!(
                "Play the match again here ({} KB to fetch)",
                bytes.div_ceil(1024)
            ))
            .clicked()
        {
            back = Back::Watch;
        }
        if let Some(Err(why)) = &opened.replay {
            ui.label(egui::RichText::new(why).size(13.0).color(palette::DANGER));
        }
    });
    back
}

fn centred_note(ui: &mut egui::Ui, words: &str, colour: egui::Color32) {
    ui.add_space(30.0);
    ui.vertical_centered(|ui| say(ui, words, colour));
    ui.add_space(30.0);
}

fn match_detail(ui: &mut egui::Ui, detail: &MatchDetail, names: &Names) {
    let entry = &detail.entry;
    let (word, colour) = outcome_words(entry.outcome, entry.resigned, entry.ending);
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(word).size(20.0).color(colour));
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(setting(entry))
                .size(16.0)
                .color(palette::PARCHMENT),
        );
    });
    let kind = match entry.kind {
        Kind::Multiplayer => "Multiplayer",
        Kind::Single => "Single-player",
    };
    let mut line = format!(
        "{kind} · {} · lasted {} · version {}",
        date(entry.started_at),
        graphs::clock(entry.seconds),
        detail.game_version
    );
    if !detail.requirements {
        line.push_str(" · no building requirements");
    }
    if !detail.goals {
        line.push_str(" · no goals");
    }
    say(ui, &line, palette::PARCHMENT_DIM);
    if let Some(why) = ending_note(entry.ending) {
        say(ui, why, palette::PARCHMENT_DIM);
    }
    if entry.console {
        say(
            ui,
            "The developer console changed this match, so it isn't counted in your totals.",
            palette::PARCHMENT_DIM,
        );
    }
    ui.add_space(6.0);
    results_table(ui, detail, names);
    ui.add_space(10.0);

    let lines: Vec<Line> = detail
        .players
        .iter()
        .map(|player| Line {
            player: player.player,
            name: player_name(player, names),
            colour: colour_of(player.colour),
        })
        .collect();
    match &detail.timeline {
        Some(timeline) => {
            graphs::legend(ui, &lines);
            ui.add_space(4.0);
            let gap = 10.0;
            let width = ((ui.available_width() - gap) / 2.0).max(150.0);
            let age_name = |age: u8| names.age(age);
            for row in [[0, 1], [2, 3]] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for chart in row {
                        graphs::chart(
                            ui,
                            timeline,
                            chart,
                            &lines,
                            &age_name,
                            egui::vec2(width, CHART_HEIGHT),
                        );
                    }
                });
            }
        }
        None => say(
            ui,
            "The graphs of a match are kept for 90 days.",
            palette::PARCHMENT_DIM,
        ),
    }
}

/// Each player's line: name, empire, leader, outcome and figures.
fn results_table(ui: &mut egui::Ui, detail: &MatchDetail, names: &Names) {
    let heading = |ui: &mut egui::Ui, word: &str| {
        ui.label(egui::RichText::new(word).size(12.5).color(palette::GOLD));
    };
    egui::Grid::new(("results", detail.entry.id.to_string()))
        .striped(true)
        .spacing(egui::vec2(16.0, 6.0))
        .show(ui, |ui| {
            for word in [
                "Player",
                "Empire",
                "Leader",
                "Outcome",
                "Age",
                "Population",
                "Army",
            ] {
                heading(ui, word);
            }
            heading(ui, "Land");
            heading(ui, "Wonders");
            if detail.goals {
                heading(ui, "Goals");
            }
            heading(ui, "Loot");
            ui.end_row();
            for player in &detail.players {
                ui.horizontal(|ui| {
                    let (swatch, _) =
                        ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(swatch, 2.0, colour_of(player.colour));
                    let mut name = egui::RichText::new(player_name(player, names)).size(14.0);
                    name = if player.you {
                        name.color(palette::GOLD_BRIGHT)
                    } else {
                        name.color(palette::PARCHMENT)
                    };
                    ui.label(name);
                });
                cell(ui, &names.empire(&player.empire));
                cell(ui, &names.leader(&player.leader));
                let (word, colour) =
                    outcome_words(player.outcome, player.resigned, Ending::Decided);
                let outcome = ui.label(egui::RichText::new(word).size(14.0).color(colour));
                if let Some(at) = player.defeated_at.or(player.left_at) {
                    outcome.on_hover_text(format!("At {}", graphs::clock(at)));
                }
                let figures = &player.figures;
                cell(ui, &names.age(figures.age));
                cell(ui, &graphs::grouped(figures.population));
                cell(ui, &graphs::grouped(figures.army));
                cell(ui, &graphs::shown(2, figures.land));
                cell(ui, &figures.wonders.to_string());
                if detail.goals {
                    cell(ui, &figures.goals.to_string());
                }
                cell(ui, &graphs::grouped(figures.loot));
                ui.end_row();
            }
        });
}

fn cell(ui: &mut egui::Ui, words: &str) {
    ui.label(
        egui::RichText::new(words)
            .size(14.0)
            .color(palette::PARCHMENT),
    );
}

/// A player as the table names them: a computer by its empire.
fn player_name(player: &PlayerResult, names: &Names) -> String {
    if player.human {
        player.name.clone()
    } else {
        format!("{} (computer)", names.empire(&player.empire))
    }
}

fn colour_of(colour: u8) -> egui::Color32 {
    let table = crate::render::TEAM_RGB;
    let [r, g, b] = table[usize::from(colour).min(table.len() - 1)];
    egui::Color32::from_rgb(r, g, b)
}

/// Map, how it is won, and the computers' level: "Islands · Conquest · Hard".
fn setting(entry: &Entry) -> String {
    let map = map_from_label(&entry.map).map_or(entry.map.as_str(), |map| map.label());
    let victory = victory_from_label(&entry.victory)
        .map_or(entry.victory.as_str(), |victory| victory.label());
    let mut line = format!("{map} · {victory}");
    let computers = entry.rivals.iter().any(|rival| !rival.human);
    if computers {
        if let Some(difficulty) = difficulty_from_label(&entry.difficulty) {
            line.push_str(" · ");
            line.push_str(difficulty.label());
        }
    }
    line
}

/// How the match went for the player, and its colour.
fn outcome_words(
    outcome: Outcome,
    resigned: bool,
    ending: Ending,
) -> (&'static str, egui::Color32) {
    match outcome {
        Outcome::Won => ("Won", palette::BONUS),
        Outcome::Defeated if resigned => ("Resigned", palette::DANGER),
        Outcome::Defeated => ("Defeated", palette::DANGER),
        Outcome::Left => ("Left", palette::PARCHMENT_DIM),
        Outcome::Unfinished if ending == Ending::Running => ("Playing", palette::GOLD),
        Outcome::Unfinished => ("Unfinished", palette::PARCHMENT_DIM),
    }
}

/// Why a match stopped, when nobody won it.
fn ending_note(ending: Ending) -> Option<&'static str> {
    match ending {
        Ending::Running => Some("This match is still being played."),
        Ending::Abandoned => Some("Every player left before anyone won."),
        Ending::ServerShutdown => Some("The server stopped during this match."),
        Ending::ServerError => Some("This match failed on the server."),
        Ending::Unfinished => Some("Nobody had won when it was left: a save may carry it on."),
        Ending::Decided => None,
    }
}

fn say(ui: &mut egui::Ui, words: &str, colour: egui::Color32) {
    ui.label(egui::RichText::new(words).size(14.0).color(colour));
}

/// "1 match", "3 matches".
fn count(n: u32, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Time played: "45 min", "5 h 20 min".
fn duration(seconds: u64) -> String {
    let minutes = seconds / 60;
    if minutes < 60 {
        format!("{minutes} min")
    } else {
        format!("{} h {} min", minutes / 60, minutes % 60)
    }
}

/// When a match began, for the list: how long ago within the last week,
/// else its date.
fn when(started_at: i64, now: u64) -> String {
    let then = started_at.max(0) as u64;
    if now.saturating_sub(then) < RECENT_SECONDS {
        crate::save_load::ago(then, now)
    } else {
        date(started_at)
    }
}

/// "3 Dec 2026", in UTC.
fn date(seconds: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (year, month, day) = civil(seconds.div_euclid(86_400));
    format!("{day} {} {year}", MONTHS[(month - 1) as usize])
}

/// The calendar date `days` after 1 January 1970: year, month, day.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u32;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chip_cuts_a_long_address_short() {
        assert_eq!(chip_words("player@example.com"), "player@example.com");
        let long = "someone.with.a.very.long.name@example.com";
        let cut = chip_words(long);
        assert_eq!(cut.chars().count(), CHIP_CHARS);
        assert!(cut.ends_with('…'));
        assert!(long.starts_with(cut.trim_end_matches('…')));
    }

    #[test]
    fn a_player_who_led_no_empire_is_named_as_such() {
        let empires = sim::GameData::embedded().empires.clone();
        let names = Names {
            empires: Some(&empires),
            ages: &[],
        };
        assert_eq!(
            names.ruled("british", "elizabeth"),
            "British Empire under Elizabeth I"
        );
        assert_eq!(names.ruled("british", ""), "British Empire");
        assert_eq!(names.ruled("", ""), "No empire");
        assert_eq!(names.empire(""), "–");
        assert_eq!(names.leader(""), "–");
    }

    #[test]
    fn dates_read_as_the_calendar_has_them() {
        assert_eq!(date(0), "1 Jan 1970");
        assert_eq!(date(1_765_000_000), "6 Dec 2025");
        // A leap day, and the day after.
        assert_eq!(date(951_782_400), "29 Feb 2000");
        assert_eq!(date(951_868_800), "1 Mar 2000");
        assert_eq!(date(-86_400), "31 Dec 1969");
    }

    #[test]
    fn a_recent_match_reads_as_how_long_ago() {
        let now = 1_765_000_000;
        assert_eq!(when(now as i64 - 3 * 3_600, now), "3 hours ago");
        assert_eq!(when(now as i64 - 30 * 86_400, now), "6 Nov 2025");
    }

    #[test]
    fn totals_read_in_words() {
        assert_eq!(count(1, "match", "matches"), "1 match");
        assert_eq!(count(0, "win", "wins"), "0 wins");
        assert_eq!(duration(45 * 60 + 10), "45 min");
        assert_eq!(duration(5 * 3_600 + 20 * 60), "5 h 20 min");
    }

    #[test]
    fn a_resignation_and_a_match_still_on_say_so() {
        assert_eq!(
            outcome_words(Outcome::Defeated, true, Ending::Decided).0,
            "Resigned"
        );
        assert_eq!(
            outcome_words(Outcome::Unfinished, false, Ending::Running).0,
            "Playing"
        );
        assert_eq!(
            outcome_words(Outcome::Unfinished, false, Ending::ServerShutdown).0,
            "Unfinished"
        );
    }
}
