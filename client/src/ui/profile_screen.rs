//! The Profile page (`GameState::Profile`): the player's account and the
//! matches it holds, as the game's server keeps them
//! (`docs/accounts-plan.md`). It opens from the account's button in the
//! corner of the main menu ([`account_chip`]), and from a match's Results.
//!
//! The account is on the left (`account_panel::in_place`: who the player
//! is, signing in, and what can be done with the account) and the match
//! history on the right: the summary, multiplayer and single-player apart,
//! and under it the list, newest first, every match or one kind, a page at
//! a time. A window too narrow for both ([`side_by_side`]) shows one at a
//! time, by a tab. A match opened from the list takes the whole page: its
//! results table and graphs (`graphs.rs`).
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

use super::account_panel::{self, account_label, invite_to_sign_in, AccountPanel};
use super::graphs::{self, Line};
use super::theme::{self, palette};
use crate::account::{Account, Standing};
use crate::game_state::GameState;
use crate::http::{Method, Pending, UNREACHABLE};

/// The most the page is wide.
const WIDEST: f32 = 1180.0;
/// The plaque's margin at each side.
const MARGIN: f32 = 24.0;
/// How wide the account is, beside the history.
const ACCOUNT_COLUMN: f32 = 280.0;
/// Between the two, with a rule down its middle.
const COLUMN_GAP: f32 = 28.0;
/// The narrowest the history may be beside the account: with less room the
/// page shows one of the two at a time.
const NARROWEST_HISTORY: f32 = 560.0;
/// The widest the account is drawn with the page to itself: as wide as it
/// is as a panel.
const ACCOUNT_ALONE: f32 = 470.0;
/// Room kept under the page's parts for its row of buttons.
const FOOTER: f32 = 50.0;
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
    replay: ReplayRequest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReplayAction {
    Watch,
    Download,
}

enum ReplayRequest {
    Idle,
    Fetching(ReplayAction, Pending),
    Saved(String),
    Failed(String),
}

impl Opened {
    fn new(id: MatchId, retries: u8) -> Self {
        Self {
            id,
            fetch: Fetch::Idle,
            retries,
            wait: 0.0,
            replay: ReplayRequest::Idle,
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

/// Keep the original bytes even if this build can't play that protocol.
/// Reject an incomplete response or a non-replay (e.g. an HTML error page).
fn replay_file(id: MatchId, expected: Option<u32>, bytes: &[u8]) -> Result<String, String> {
    if expected.map(|n| n as usize) != Some(bytes.len())
        || bytes.len() <= protocol::replay::MAGIC.len() + 2
        || bytes.len() > protocol::replay::MAX_REPLAY_BYTES
        || Replay::version_of(bytes).is_none()
    {
        return Err("The replay download was invalid or incomplete. Try again.".to_owned());
    }
    Ok(format!("rise-of-empires-{id}.rrpl"))
}

/// Which of the page's two parts shows, in a window too narrow for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Matches,
    Account,
}

/// Whether a page `inner` wide inside its margins shows the account beside
/// the match history.
fn side_by_side(inner: f32) -> bool {
    inner >= ACCOUNT_COLUMN + COLUMN_GAP + NARROWEST_HISTORY
}

/// The Profile page.
#[derive(Resource, Default)]
pub struct ProfileScreen {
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
    tab: Tab,
}

impl ProfileScreen {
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
pub fn not_heading_to_profile(screen: Res<ProfileScreen>) -> bool {
    screen.after_match.is_none()
}

/// The main menu, entered from a match's Results: on to the match, on the
/// Profile page.
pub fn go_on_to_profile(screen: Res<ProfileScreen>, mut next_state: ResMut<NextState<GameState>>) {
    if screen.after_match.is_some() {
        next_state.set(GameState::Profile);
    }
}

pub fn open_profile_screen(
    mut screen: ResMut<ProfileScreen>,
    mut account: ResMut<Account>,
    mut panel: ResMut<AccountPanel>,
) {
    let after_match = screen.after_match.take();
    let mut ages: Vec<(u32, String)> = sim::GameData::embedded()
        .tech_tree
        .ages
        .into_iter()
        .map(|age| (age.order, age.name))
        .collect();
    ages.sort();
    *screen = ProfileScreen {
        ages: ages.into_iter().map(|(_, name)| name).collect(),
        opened: after_match.map(|id| Opened::new(id, RETRIES)),
        ..ProfileScreen::default()
    };
    // The account at rest, asked about afresh.
    panel.show_in_place(&mut account);
    screen.ask_list(&account);
}

/// Let what the page asked go: nothing waits on it once it is shut.
pub fn close_profile_screen(mut screen: ResMut<ProfileScreen>) {
    let after_match = screen.after_match.take();
    *screen = ProfileScreen {
        after_match,
        ..ProfileScreen::default()
    };
}

#[allow(clippy::too_many_arguments)]
pub fn ui_profile_screen(
    mut contexts: EguiContexts,
    mut screen: ResMut<ProfileScreen>,
    mut account: ResMut<Account>,
    mut panel: ResMut<AccountPanel>,
    mut next_state: ResMut<NextState<GameState>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    empires: Option<Res<sim::EmpireData>>,
    mut replays: ResMut<crate::replay::PendingReplay>,
) {
    let screen = &mut *screen;
    account_panel::tend(&mut panel, &mut account);
    screen.list.hear();
    // Signed in or out, or the account deleted: another history.
    let now_for = (*account.key(), account.email().map(str::to_owned));
    if screen.asked_for.as_ref() != Some(&now_for) {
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
        let arrived = match &opened.replay {
            ReplayRequest::Fetching(action, pending) => {
                pending.take().map(|result| (*action, result))
            }
            _ => None,
        };
        if let (Some((action, outcome)), Fetch::Got(detail)) = (arrived, &opened.fetch) {
            let result = outcome.and_then(|answer| {
                if !answer.ok() {
                    return Err(answer.refusal().message);
                }
                match action {
                    ReplayAction::Watch => {
                        replays.0 = Some(watch(read_replay(&answer.body)?, detail));
                        next_state.set(GameState::InGame);
                        Ok(ReplayRequest::Idle)
                    }
                    ReplayAction::Download => {
                        let name = replay_file(opened.id, detail.replay_bytes, &answer.body)?;
                        super::download::save(&name, "application/octet-stream", &answer.body)
                            .map(ReplayRequest::Saved)
                    }
                }
            });
            opened.replay = result.unwrap_or_else(ReplayRequest::Failed);
        }
    }
    // Esc: out of the match opened, else a step back with the account
    // (which keeps Esc while a code is on its way), else the main menu.
    if keyboard.just_pressed(KeyCode::Escape) {
        if screen.opened.is_some() {
            screen.opened = None;
        } else if !account_panel::esc_in_place(&mut panel) {
            next_state.set(GameState::MainMenu);
        }
    }

    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    theme::paint_atlas_backdrop(ctx);
    let ages = screen.ages.clone();
    let names = Names {
        empires: empires.as_deref(),
        ages: &ages,
    };
    let screen_rect = ctx.viewport_rect();
    let width = (screen_rect.width() - 60.0).clamp(320.0, WIDEST);
    let height = (screen_rect.height() - 60.0).max(300.0);
    let inner = width - 2.0 * MARGIN;
    let mut back = Back::Stay;
    {
        let shown: &ProfileScreen = screen;
        egui::Area::new(egui::Id::new("profile_screen"))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                let plaque = theme::plaque_frame()
                    .inner_margin(egui::Margin::symmetric(MARGIN as i8, 18))
                    .show(ui, |ui| {
                        ui.set_width(inner);
                        ui.set_max_height(height - 36.0);
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.vertical_centered(|ui| {
                            theme::paint_heading(ui, "Profile", &who(&account));
                        });
                        ui.add_space(4.0);
                        back = if shown.opened.is_some() {
                            entry_view(ui, shown, &names)
                        } else {
                            parts(ui, shown, &mut panel, &mut account, &names)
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
        Back::Replay(action) => {
            if let Some(opened) = screen.opened.as_mut() {
                let pending = account.request(Method::Get, &replay_path(opened.id), None);
                opened.replay = ReplayRequest::Fetching(action, pending);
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
        Back::Retry => {
            // The server may be back: ask about the account as well.
            account.refresh();
            screen.ask_list(&account);
        }
        Back::Tab(tab) => screen.tab = tab,
        Back::SignIn => {
            screen.tab = Tab::Account;
            panel.sign_in();
        }
    }
}

/// What the player did on the page.
enum Back {
    Stay,
    ToList,
    ToMenu,
    Open(MatchId),
    Page(usize),
    Filter(Option<Kind>),
    Retry,
    Replay(ReplayAction),
    /// The other of the page's two parts, in a narrow window.
    Tab(Tab),
    /// On to the account, where the address to sign in with is typed.
    SignIn,
}

/// Where the list is in its pages: how many entries it skips, how many it
/// shows, and whether there are older ones.
type Paging = Option<(usize, usize, bool)>;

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

/// Whose profile it is, under the page's title.
fn who(account: &Account) -> String {
    match (account.email(), &account.standing) {
        (Some(email), _) => email.to_owned(),
        (None, Standing::Known(_)) => "Playing as a guest".to_owned(),
        (None, Standing::Unknown) => "Asking the server…".to_owned(),
        (None, Standing::Off | Standing::Unreachable) => "Offline".to_owned(),
    }
}

/// Which matches the history holds, beside its title.
fn kept_to(account: &Account) -> &'static str {
    match account.email() {
        Some(_) => "Every match you have played",
        None => "Every match played on this copy of the game",
    }
}

/// The button in the top right corner of the main menu that opens the
/// Profile page: it reads the address signed in, or "Profile". Whether it
/// was clicked.
pub fn account_chip(ctx: &egui::Context, account: &Account) -> bool {
    // Clear of the button that leaves the browser's full screen.
    let right = 18.0 + super::fullscreen::corner_room();
    let mut clicked = false;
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
                "Your match history, and signing in to keep it on every computer and browser"
                    .to_owned()
            } else if label == full {
                "Your match history and your account".to_owned()
            } else {
                format!("{full}: your match history and your account")
            };
            clicked = theme::atlas_button(ui, &label, size, true)
                .on_hover_text(about)
                .clicked();
        });
    clicked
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

/// The page at rest: the account and the match history, side by side
/// where there is room for both, else one at a time by its tab, and the
/// row of buttons under them.
fn parts(
    ui: &mut egui::Ui,
    screen: &ProfileScreen,
    panel: &mut AccountPanel,
    account: &mut Account,
    names: &Names,
) -> Back {
    let mut back = Back::Stay;
    let mut paging = None;
    let width = ui.available_width();
    if side_by_side(width) {
        let height = (ui.available_height() - FOOTER).max(ROW_HEIGHT * 3.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            column(ui, egui::vec2(ACCOUNT_COLUMN, height), |ui| {
                account_part(ui, panel, account, true);
            });
            // A rule between the two.
            let (gap, _) =
                ui.allocate_exact_size(egui::vec2(COLUMN_GAP, height), egui::Sense::hover());
            ui.painter().vline(
                gap.center().x,
                gap.y_range(),
                egui::Stroke::new(1.0_f32, theme::with_alpha(palette::GOLD_DIM, 120)),
            );
            let history = width - ACCOUNT_COLUMN - COLUMN_GAP;
            column(ui, egui::vec2(history, height), |ui| {
                (back, paging) = history_part(ui, screen, account, names, true);
            });
        });
        return footer(ui, back, paging);
    }

    // One at a time, named by its tab.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (word, tab) in [("Match history", Tab::Matches), ("Account", Tab::Account)] {
            let lit = screen.tab == tab;
            let text = egui::RichText::new(word).size(15.0).color(if lit {
                palette::GOLD_BRIGHT
            } else {
                palette::PARCHMENT_DIM
            });
            if ui.selectable_label(lit, text).clicked() && !lit {
                back = Back::Tab(tab);
            }
        }
    });
    theme::paint_divider(ui, width);
    let height = (ui.available_height() - FOOTER).max(ROW_HEIGHT * 3.0);
    match screen.tab {
        Tab::Matches => column(ui, egui::vec2(width, height), |ui| {
            // A guest's list is kept on this copy alone: they are asked to
            // sign in, over it.
            if account.suggest_sign_in() && invite_to_sign_in(ui, true) {
                back = Back::SignIn;
            }
            let (did, pages) = history_part(ui, screen, account, names, false);
            if !matches!(did, Back::Stay) {
                back = did;
            }
            paging = pages;
        }),
        Tab::Account => {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                // No wider than it is as a panel, in the middle.
                let alone = width.min(ACCOUNT_ALONE);
                ui.add_space((width - alone) / 2.0);
                column(ui, egui::vec2(alone, height), |ui| {
                    account_part(ui, panel, account, false);
                });
            })
            .inner
        }
    }
    footer(ui, back, paging)
}

/// A part of the page, of exactly `size`, laid out from its top.
fn column(ui: &mut egui::Ui, size: egui::Vec2, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_min_size(size);
        ui.set_max_width(size.x);
        add(ui);
    });
}

/// A part's title, and a note beside it.
fn title(ui: &mut egui::Ui, words: &str, note: &str) {
    ui.horizontal(|ui| {
        let galley = theme::display_galley(ui, words, 17.0, 1.5, palette::GOLD);
        let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
        ui.painter().galley(rect.min, galley, palette::GOLD);
        if !note.is_empty() {
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(note)
                    .size(12.5)
                    .color(palette::PARCHMENT_DIM),
            );
        }
    });
}

/// The account's part: who the player is and what they can do with their
/// account, each step of it in place (`account_panel::in_place`).
fn account_part(ui: &mut egui::Ui, panel: &mut AccountPanel, account: &mut Account, titled: bool) {
    if titled {
        title(ui, "Account", "");
    }
    // A short window scrolls it.
    egui::ScrollArea::vertical()
        .id_salt("profile_account")
        .max_height(ui.available_height())
        .auto_shrink([false, true])
        .show(ui, |ui| account_panel::in_place(ui, panel, account));
}

/// The match history's part: the totals, the filter and the list. What the
/// player did in it, and where the list is in its pages.
fn history_part(
    ui: &mut egui::Ui,
    screen: &ProfileScreen,
    account: &Account,
    names: &Names,
    titled: bool,
) -> (Back, Paging) {
    let mut back = Back::Stay;
    if titled {
        title(ui, "Match history", kept_to(account));
    }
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
        return (back, None);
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

    match &screen.list {
        Fetch::Idle | Fetch::Asking(_) => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| say(ui, "Asking the server…", palette::PARCHMENT_DIM));
        }
        Fetch::Failed { why, .. } => {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| say(ui, why, palette::DANGER));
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
        }
        Fetch::Got(page) => {
            let now = crate::save_load::now_seconds();
            egui::ScrollArea::vertical()
                .id_salt("profile_matches")
                .max_height(ui.available_height().max(ROW_HEIGHT * 2.0))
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
    (back, paging)
}

/// The buttons under the page: the way back, and the list's newer and
/// older pages.
fn footer(ui: &mut egui::Ui, mut back: Back, paging: Paging) -> Back {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if theme::atlas_button(ui, "Main Menu", BUTTON, true).clicked() {
            back = Back::ToMenu;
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
            let mut line = format!(
                "{} · {} · {} played",
                count(totals.matches, "match", "matches"),
                count(totals.wins, "win", "wins"),
                duration(totals.seconds)
            );
            if let Some(empire) = totals.empire.as_ref().filter(|empire| !empire.is_empty()) {
                line.push_str(&format!(" · most often {}", names.empire(empire)));
            }
            // A column's own layout justifies its text, which spreads the
            // words of a line that wraps.
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.label(egui::RichText::new(title).size(15.0).color(palette::GOLD));
                ui.label(
                    egui::RichText::new(line)
                        .size(13.5)
                        .color(palette::PARCHMENT),
                );
            });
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
    let setting = painter.layout_no_wrap(
        setting(entry),
        egui::FontId::proportional(14.5),
        palette::PARCHMENT,
    );
    // Who was led starts halfway along, or, in a narrow list, clear of the
    // setting.
    let right = (rect.left() + rect.width() * 0.52).max(middle + setting.size().x + 18.0);
    painter.galley(egui::pos2(middle, top), setting, palette::PARCHMENT);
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
    // On one line: a long list of rivals is cut short, and told in full
    // under the pointer.
    let mut job = egui::text::LayoutJob::simple_singleline(
        rivals.clone(),
        egui::FontId::proportional(12.0),
        palette::PARCHMENT_DIM,
    );
    job.wrap = egui::text::TextWrapping {
        max_width: (rect.right() - right - 12.0).max(40.0),
        max_rows: 1,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    let galley = painter.layout_job(job);
    let cut = galley.elided;
    painter.galley(
        egui::pos2(right, bottom - galley.size().y),
        galley,
        palette::PARCHMENT_DIM,
    );
    let response = response.on_hover_cursor(egui::CursorIcon::Default);
    if cut {
        response.on_hover_text(rivals)
    } else {
        response
    }
}

/// The match opened: its results and graphs.
fn entry_view(ui: &mut egui::Ui, screen: &ProfileScreen, names: &Names) -> Back {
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
    let replay_bytes = detail.and_then(|detail| detail.replay_bytes);
    let back_size = egui::vec2(90.0, BUTTON.y);
    let download_size = egui::vec2(190.0, BUTTON.y);
    let gap = 10.0;
    let note = match &opened.replay {
        ReplayRequest::Saved(text) => Some((text, palette::BONUS)),
        ReplayRequest::Failed(why) => Some((why, palette::DANGER)),
        _ => None,
    };
    if let Some(detail) = detail {
        let mut footer = FOOTER;
        if replay_bytes.is_some()
            && ui.available_width() < back_size.x + BUTTON.x + download_size.x + 2.0 * gap
        {
            footer += BUTTON.y + ui.spacing().item_spacing.y;
        }
        if note.is_some() {
            footer += 42.0;
        }
        let height = (ui.available_height() - footer).max(60.0);
        // A wide results table must not push the replay buttons off screen.
        egui::ScrollArea::both()
            .max_height(height)
            .auto_shrink([false, true])
            .show(ui, |ui| match_detail(ui, detail, names));
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if theme::atlas_button(ui, "Back", back_size, true).clicked() {
            back = Back::ToList;
        }
        // A multiplayer match's replay, while it is kept.
        let Some(bytes) = replay_bytes else {
            return;
        };
        let fetching = match &opened.replay {
            ReplayRequest::Fetching(action, _) => Some(*action),
            _ => None,
        };
        let word = if fetching == Some(ReplayAction::Watch) {
            "Fetching…"
        } else {
            "Watch replay"
        };
        if theme::atlas_button_primary(ui, word, BUTTON, fetching.is_none())
            .on_hover_text(format!(
                "Play the match again here ({} KB to fetch)",
                bytes.div_ceil(1024)
            ))
            .clicked()
        {
            back = Back::Replay(ReplayAction::Watch);
        }
        let download = if fetching == Some(ReplayAction::Download) {
            "Downloading…"
        } else {
            "Download replay"
        };
        if theme::atlas_button(ui, download, download_size, fetching.is_none())
            .on_hover_text(format!(
                "Save the original replay file ({} KB), not a video",
                bytes.div_ceil(1024)
            ))
            .clicked()
        {
            back = Back::Replay(ReplayAction::Download);
        }
    });
    if let Some((text, color)) = note {
        ui.label(egui::RichText::new(text).size(13.0).color(color));
    }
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
    fn download_accepts_an_older_protocol_even_when_watch_cannot() {
        let id = MatchId(1);
        let bytes = b"RRPL\x01\x00\x03\x00";
        assert!(read_replay(bytes).is_err());
        assert_eq!(
            replay_file(id, Some(bytes.len() as u32), bytes).unwrap(),
            "rise-of-empires-00000000-0000-0000-0000-000000000001.rrpl"
        );
    }

    #[test]
    fn download_rejects_missing_truncated_and_non_replay_responses() {
        let id = MatchId(1);
        let bytes = b"RRPL\x01\x00\x03\x00";
        assert!(replay_file(id, None, bytes).is_err());
        assert!(replay_file(id, Some(9), bytes).is_err());
        assert!(replay_file(id, Some(6), &bytes[..6]).is_err());
        assert!(replay_file(id, Some(8), b"<html />").is_err());
    }

    #[test]
    fn a_narrow_page_shows_one_part_at_a_time() {
        // The widest page has room for the account beside the history, and
        // so has an ordinary window's.
        assert!(side_by_side(WIDEST - 2.0 * MARGIN));
        assert!(side_by_side(1220.0 - 2.0 * MARGIN));
        // A narrow one has not: the history would be too narrow to read.
        assert!(!side_by_side(800.0 - 2.0 * MARGIN));
        assert!(!side_by_side(320.0 - 2.0 * MARGIN));
        // Where they are side by side the history keeps its least width.
        let least = ACCOUNT_COLUMN + COLUMN_GAP + NARROWEST_HISTORY;
        assert!(side_by_side(least));
        assert!(!side_by_side(least - 1.0));
    }

    #[test]
    fn the_page_says_whose_profile_it_is() {
        let mut account = Account::load_or_make();
        assert_eq!(who(&account), "Asking the server…");
        account.told(protocol::history::AccountInfo::default());
        assert_eq!(who(&account), "Playing as a guest");
        assert_eq!(
            kept_to(&account),
            "Every match played on this copy of the game"
        );
        account.told(protocol::history::AccountInfo {
            email: Some("ada@example.com".to_owned()),
            signin: true,
            ..Default::default()
        });
        assert_eq!(who(&account), "ada@example.com");
        assert_eq!(kept_to(&account), "Every match you have played");
        account.standing = Standing::Unreachable;
        assert_eq!(who(&account), "Offline");
    }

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
