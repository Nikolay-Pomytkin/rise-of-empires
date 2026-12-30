//! The account: guest or signed in, signing in by email, and what a player
//! can do with their account (`docs/accounts-plan.md`). Profile and
//! Multiplayer share this panel, including the email and code steps.
//!
//! Signing in is a code sent to the address typed, typed back here; the
//! browser game also finishes it when the email's link is opened in the
//! same browser (`account::Account::await_link`), whether or not the panel
//! is still open. While the panel waits for a code Esc doesn't go back
//! (`esc_at`): the player is on their way to their email, so in the browser
//! it leaves full screen. Changing the address
//! takes a code sent to the new one and one sent to the current one, and
//! deleting a signed-in account a code sent to it, so a copy's key alone
//! can do neither.

use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use protocol::history::{
    clean_code, clean_email, AccountInfo, ACCOUNT_PATH, DELETE_START_PATH, EMAIL_FINISH_PATH,
    EMAIL_START_PATH, EXPORT_PATH, MAX_EMAIL_CHARS, SIGNIN_FINISH_PATH, SIGNIN_START_PATH,
    SIGNOUT_PATH,
};

use super::play_menu::{
    frame::{action_button, flow_button, heading},
    MUTED, TEXT,
};
use super::theme::{self, palette};
use crate::account::{Account, Standing};
use crate::http::{Method, Pending, UNREACHABLE};

const WIDTH: f32 = 470.0;
const BUTTON: egui::Vec2 = egui::vec2(220.0, 36.0);
const FIELD_HEIGHT: f32 = 32.0;

/// Where the panel is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
enum Step {
    #[default]
    Overview,
    /// Typing the address to sign in with.
    SignInAddress,
    /// The code is on its way: typing it.
    SignInCode,
    /// Typing the new address.
    ChangeAddress,
    /// Two codes on their way: typing both.
    ChangeCodes,
    /// Asked: sign out of this copy, or every copy.
    SignOut { everywhere: bool },
    /// Asked: delete the account. A signed-in one is sent a code first.
    Delete,
    /// The code to delete a signed-in account is on its way.
    DeleteCode,
}

impl Step {
    /// Whether a code sent by email is typed in here.
    fn takes_a_code(self) -> bool {
        matches!(
            self,
            Step::SignInCode | Step::ChangeCodes | Step::DeleteCode
        )
    }
}

/// What Esc does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Esc {
    /// Shut the panel.
    Close,
    /// Back to the overview.
    Back,
    /// Stay: a code is on its way, and the player who presses Esc now is
    /// leaving full screen for their email, not giving the code up. Only
    /// the step's own Back or Cancel leaves it.
    Stay,
}

fn esc_at(step: Step) -> Esc {
    match step {
        Step::Overview => Esc::Close,
        step if step.takes_a_code() => Esc::Stay,
        _ => Esc::Back,
    }
}

/// What the panel has asked the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    SignInCode,
    SignIn,
    ChangeCodes,
    Change,
    SignOut,
    DeleteCode,
    Delete,
    Export,
}

/// Where the player is with their account: at rest, or at a step of
/// signing in, changing the address, signing out or deleting it.
#[derive(Resource, Default)]
pub struct AccountPanel {
    open: bool,
    step: Step,
    /// The address typed: to sign in with, or the new one.
    email: String,
    code: String,
    /// The code sent to the current address, to change it.
    current_code: String,
    asking: Option<(Asked, Pending)>,
    /// What went wrong, in the server's words.
    problem: Option<String>,
    /// Good news, under the buttons.
    news: Option<String>,
    focus: bool,
}

impl AccountPanel {
    pub fn open_overview(&mut self) {
        *self = Self {
            open: true,
            ..default()
        };
    }

    /// An invitation to sign in goes straight to the email field.
    pub fn open_to_sign_in(&mut self, account: &mut Account) {
        self.open_overview();
        account.refresh();
        self.go(Step::SignInAddress);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn go(&mut self, step: Step) {
        self.step = step;
        self.problem = None;
        self.news = None;
        self.focus = true;
        if matches!(step, Step::SignInAddress | Step::ChangeAddress) {
            self.code.clear();
            self.current_code.clear();
        }
    }

    fn ask(&mut self, asked: Asked, pending: Pending) {
        self.problem = None;
        self.news = None;
        self.asking = Some((asked, pending));
    }

    fn busy(&self) -> bool {
        self.asking.is_some()
    }
}

/// Shut it on leaving the screens it opens over.
pub fn close_account_panel(mut panel: ResMut<AccountPanel>) {
    *panel = AccountPanel::default();
}

/// A website page: the privacy policy, the terms. The browser game is at
/// `/play/` on the same site.
pub fn site_page(page: &str) -> String {
    if cfg!(target_arch = "wasm32") {
        format!("../{page}/")
    } else {
        format!("https://rise-of-empires.com/{page}/")
    }
}

/// Open a website page in a new tab, or the player's browser.
pub fn open_site_page(ctx: &egui::Context, page: &str) {
    let url = site_page(page);
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        if let Some(window) = web_sys::window() {
            let _ = window.open_with_url_and_target(&url, "_blank");
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    ctx.open_url(egui::OpenUrl::new_tab(url));
}

/// What the main menu button to the Profile page says: the address of an
/// account signed in, else "Profile", which is where a guest's matches are
/// too.
pub fn account_label(account: &Account) -> String {
    account
        .email()
        .map_or_else(|| "Profile".to_owned(), str::to_owned)
}

/// Why a guest should sign in, as the suggestions to do so say it.
pub const SIGN_IN_WHY: &str = "You're playing as a guest. Sign in to keep your match \
                               history on every computer and browser.";

/// Each frame the account is shown: take in what the server said, and a
/// sign-in the email's link finished.
fn tend(panel: &mut AccountPanel, account: &mut Account) {
    hear(panel, account);
    // The browser game, waiting on the code: the website's page may have
    // finished the sign-in from the email's link.
    if panel.step == Step::SignInCode && account.email().is_some() && !panel.busy() {
        let email = account.email().unwrap_or_default().to_owned();
        panel.go(Step::Overview);
        panel.news = Some(format!("Signed in as {email}."));
    }
}

/// Esc while a code is on its way: the player is leaving full screen for
/// their email.
fn stay_for_the_code(panel: &mut AccountPanel) {
    super::fullscreen::set_fullscreen(false);
    // Esc takes the keyboard from the line being typed in; a step with one
    // line gets it back.
    panel.focus = panel.step != Step::ChangeCodes;
}

/// How the last thing asked went, under the buttons.
fn notes(ui: &mut egui::Ui, panel: &AccountPanel) {
    if let Some(problem) = &panel.problem {
        ui.vertical_centered(|ui| say(ui, problem, palette::DANGER));
    }
    if let Some(news) = &panel.news {
        ui.vertical_centered(|ui| say(ui, news, palette::BONUS));
    }
    if panel.busy() {
        ui.vertical_centered(|ui| say(ui, "Asking the server…", palette::PARCHMENT_DIM));
    }
}

/// Take in what the server said to the panel's last request.
fn hear(panel: &mut AccountPanel, account: &mut Account) {
    let Some((asked, outcome)) = panel
        .asking
        .as_ref()
        .and_then(|(asked, pending)| Some((*asked, pending.take()?)))
    else {
        return;
    };
    panel.asking = None;
    let answer = match outcome {
        Ok(answer) => answer,
        Err(why) => {
            panel.problem = Some(why);
            return;
        }
    };
    if !answer.ok() {
        panel.problem = Some(answer.refusal().message);
        return;
    }
    match asked {
        Asked::SignInCode => {
            account.await_link(&panel.email);
            panel.go(Step::SignInCode);
        }
        Asked::SignIn | Asked::Change => {
            if let Some(info) = answer.json::<AccountInfo>() {
                let email = info.email.clone().unwrap_or_default();
                account.told(info);
                account.stop_awaiting_link();
                panel.go(Step::Overview);
                panel.news = Some(match asked {
                    Asked::SignIn => format!("Signed in as {email}."),
                    _ => format!("Your address is now {email}."),
                });
            } else {
                account.refresh();
                panel.go(Step::Overview);
            }
        }
        Asked::ChangeCodes => panel.go(Step::ChangeCodes),
        Asked::DeleteCode => panel.go(Step::DeleteCode),
        Asked::SignOut => {
            account.start_over();
            panel.go(Step::Overview);
            panel.news = Some("Signed out. This copy starts over as a new guest.".to_owned());
        }
        Asked::Delete => {
            account.start_over();
            panel.go(Step::Overview);
            panel.news = Some(
                "Your account and its history are deleted. This copy is a new guest.".to_owned(),
            );
        }
        Asked::Export => {
            match super::download::save(
                "rise-of-empires-account.json",
                "application/json",
                &answer.body,
            ) {
                Ok(said) => panel.news = Some(said),
                Err(why) => panel.problem = Some(why),
            }
        }
    }
}

pub fn ui_account_panel(
    mut contexts: EguiContexts,
    sheet: Res<super::PauseMenuState>,
    images: Res<Assets<Image>>,
    mut panel: ResMut<AccountPanel>,
    mut account: ResMut<Account>,
    keyboard: Res<ButtonInput<KeyCode>>,
) {
    if !panel.open {
        return;
    }
    tend(&mut panel, &mut account);
    if keyboard.just_pressed(KeyCode::Escape) {
        match esc_at(panel.step) {
            Esc::Close => {
                *panel = AccountPanel::default();
                return;
            }
            Esc::Back => {
                panel.go(Step::Overview);
                return;
            }
            Esc::Stay => stay_for_the_code(&mut panel),
        }
    }
    let Ok(ctx) = contexts.ctx_mut() else {
        return;
    };
    let ctx = ctx.clone();
    let texture = sheet.texture(&mut contexts, &images);
    let screen = ctx.content_rect();
    let size = egui::vec2(
        WIDTH + 60.,
        match panel.step {
            Step::SignInAddress | Step::SignOut { .. } | Step::Delete => 324.,
            Step::DeleteCode => 350.,
            Step::Overview if account.email().is_none() => 430.,
            Step::Overview => 488.,
            _ => 540.,
        },
    );
    let frame = egui::Rect::from_center_size(
        screen.center(),
        size.min((screen.size() - egui::vec2(20., 26.)).max(egui::vec2(1., 1.))),
    );
    let scale = (frame.width() / size.x).min(frame.height() / 245.);
    let id = egui::Id::new("account_panel");
    let close = egui::Modal::new(id)
        .area(
            egui::Modal::default_area(id)
                .anchor(egui::Align2::LEFT_TOP, egui::Vec2::ZERO)
                .constrain(false)
                .fade_in(false),
        )
        .frame(egui::Frame::NONE)
        .backdrop_color(egui::Color32::from_black_alpha(83))
        .show(&ctx, |ui| {
            ui.set_min_size(screen.size());
            let title = match panel.step {
                Step::SignInAddress | Step::SignInCode => "Sign in",
                Step::ChangeAddress | Step::ChangeCodes => "Change address",
                Step::SignOut { .. } => "Sign out",
                Step::Delete | Step::DeleteCode => "Delete account",
                Step::Overview => "Account",
            };
            theme::crown_window(ui, frame, scale, texture, title);
            let mut rect = frame.shrink2(egui::vec2(30., 24.) * scale);
            rect.min.y = frame.top() + 110. * scale;
            let overview = panel.step == Step::Overview;
            // Keep Close reachable while scrolling stacked actions or a long address.
            let footer = rect.center_bottom() - egui::vec2(0., BUTTON.y / 2.);
            if overview {
                rect.max.y -= BUTTON.y + 22.;
            }
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt(panel.step));
            child.set_clip_rect(rect);
            child.spacing_mut().item_spacing.y = if overview && rect.width() < 450. {
                6.
            } else {
                9.
            };
            child.spacing_mut().scroll.dormant_handle_opacity = 0.72;
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .min_scrolled_height(0.)
                .show(&mut child, |ui| {
                    body(ui, &mut panel, &mut account);
                    notes(ui, &panel);
                });
            if !overview {
                return false;
            }
            let y = rect.bottom() + 6.;
            ui.painter().hline(
                rect.x_range(),
                y,
                egui::Stroke::new(1., super::play_menu::LINE),
            );
            let r = egui::Rect::from_center_size(footer, BUTTON);
            action_button(ui, r, "Close", texture, true, true)
        })
        .inner;
    if close {
        *panel = AccountPanel::default();
    }
}

fn body(ui: &mut egui::Ui, panel: &mut AccountPanel, account: &mut Account) {
    let busy = panel.busy();
    match panel.step {
        Step::Overview => overview(ui, panel, account),
        Step::SignInAddress => {
            text(
                ui,
                "Enter your email to receive a sign-in code. If you’re new, we’ll create an account with your match history.",
            );
            let typed = field(
                ui,
                &mut panel.email,
                "you@example.com",
                MAX_EMAIL_CHARS,
                &mut panel.focus,
            );
            let address = clean_email(&panel.email);
            let go = buttons(
                ui,
                &[
                    ("Send code", address.is_some() && !busy, true),
                    ("Back", true, false),
                ],
            );
            match go.or(typed
                .filter(|_| address.is_some() && !busy)
                .map(|()| "Send code"))
            {
                Some("Send code") => {
                    let email = address.unwrap_or_default();
                    panel.email = email.clone();
                    let json = serde_json::json!({ "email": email }).to_string();
                    let pending = account.request(Method::Post, SIGNIN_START_PATH, Some(json));
                    panel.ask(Asked::SignInCode, pending);
                }
                Some(_) => panel.go(Step::Overview),
                None => {}
            }
        }
        Step::SignInCode => {
            let mut words = format!(
                "We sent a code to {}. Type it here; it works for ten minutes.",
                panel.email
            );
            if cfg!(target_arch = "wasm32") {
                words.push_str(" Or open the link in the email, in this browser.");
            }
            if super::fullscreen::is_fullscreen() {
                words.push_str(" Esc leaves full screen.");
            }
            text(ui, &words);
            let typed = field(ui, &mut panel.code, "123 456", 7, &mut panel.focus);
            let code = clean_code(&panel.code);
            let go = buttons(
                ui,
                &[
                    ("Sign in", code.is_some() && !busy, true),
                    ("Send again", !busy, false),
                    ("Back", true, false),
                ],
            );
            match go.or(typed
                .filter(|_| code.is_some() && !busy)
                .map(|()| "Sign in"))
            {
                Some("Sign in") => {
                    let json = serde_json::json!({
                        "email": panel.email,
                        "code": code.unwrap_or_default(),
                    })
                    .to_string();
                    let pending = account.request(Method::Post, SIGNIN_FINISH_PATH, Some(json));
                    panel.ask(Asked::SignIn, pending);
                }
                Some("Send again") => {
                    let json = serde_json::json!({ "email": panel.email }).to_string();
                    let pending = account.request(Method::Post, SIGNIN_START_PATH, Some(json));
                    panel.ask(Asked::SignInCode, pending);
                }
                // Back: the note of the sign-in stays, so the email's link
                // still signs in while its code works.
                Some(_) => panel.go(Step::Overview),
                None => {}
            }
        }
        Step::ChangeAddress => {
            text(
                ui,
                "Type the new address. We'll send a code to it, and another to your \
                 current address, to be sure the change is yours.",
            );
            let typed = field(
                ui,
                &mut panel.email,
                "you@example.com",
                MAX_EMAIL_CHARS,
                &mut panel.focus,
            );
            let address = clean_email(&panel.email);
            let go = buttons(
                ui,
                &[
                    ("Send codes", address.is_some() && !busy, true),
                    ("Back", true, false),
                ],
            );
            match go.or(typed
                .filter(|_| address.is_some() && !busy)
                .map(|()| "Send codes"))
            {
                Some("Send codes") => {
                    let email = address.unwrap_or_default();
                    panel.email = email.clone();
                    let json = serde_json::json!({ "email": email }).to_string();
                    let pending = account.request(Method::Post, EMAIL_START_PATH, Some(json));
                    panel.ask(Asked::ChangeCodes, pending);
                }
                Some(_) => panel.go(Step::Overview),
                None => {}
            }
        }
        Step::ChangeCodes => {
            let current = account.email().unwrap_or("your current address").to_owned();
            text(
                ui,
                &format!(
                    "We sent a code to {} and another to {current}. Type both.",
                    panel.email
                ),
            );
            label(ui, &format!("The code sent to {}", panel.email));
            let mut focus = panel.focus;
            field(ui, &mut panel.code, "123 456", 7, &mut focus);
            label(ui, &format!("The code sent to {current}"));
            let mut no_focus = false;
            let typed = field(ui, &mut panel.current_code, "123 456", 7, &mut no_focus);
            panel.focus = focus;
            let codes = clean_code(&panel.code).zip(clean_code(&panel.current_code));
            let go = buttons(
                ui,
                &[
                    ("Change address", codes.is_some() && !busy, true),
                    ("Back", true, false),
                ],
            );
            match go.or(typed
                .filter(|_| codes.is_some() && !busy)
                .map(|()| "Change address"))
            {
                Some("Change address") => {
                    let (code, current_code) = codes.unwrap_or_default();
                    let json = serde_json::json!({
                        "email": panel.email,
                        "code": code,
                        "current_code": current_code,
                    })
                    .to_string();
                    let pending = account.request(Method::Post, EMAIL_FINISH_PATH, Some(json));
                    panel.ask(Asked::Change, pending);
                }
                Some(_) => panel.go(Step::Overview),
                None => {}
            }
        }
        Step::SignOut { everywhere } => {
            text(
                ui,
                if everywhere {
                    "Sign out every copy of the game signed in to this address, this one \
                     too? Each starts over as a new guest. Your history stays with your \
                     address: sign in again to see it."
                } else {
                    "Sign out? This copy starts over as a new guest. Your history stays \
                     with your address: sign in again to see it."
                },
            );
            let word = if everywhere {
                "Sign out everywhere"
            } else {
                "Sign out"
            };
            match buttons(ui, &[(word, !busy, true), ("Cancel", true, false)]) {
                Some("Cancel") => panel.go(Step::Overview),
                Some(_) => {
                    let json = serde_json::json!({ "everywhere": everywhere }).to_string();
                    let pending = account.request(Method::Post, SIGNOUT_PATH, Some(json));
                    panel.ask(Asked::SignOut, pending);
                }
                None => {}
            }
        }
        Step::Delete => {
            let signed_in = account.email().is_some();
            text(
                ui,
                if signed_in {
                    "Delete your account and your match history? This can't be undone. \
                     In other players' histories your name becomes \u{201c}Former \
                     player\u{201d}. We'll send a code to your address to confirm."
                } else {
                    "Delete this copy's account and its match history? This can't be \
                     undone. In other players' histories your name becomes \u{201c}Former \
                     player\u{201d}."
                },
            );
            let word = if signed_in {
                "Send code"
            } else {
                "Delete account"
            };
            match buttons(ui, &[(word, !busy, true), ("Cancel", true, false)]) {
                Some("Cancel") => panel.go(Step::Overview),
                Some(_) if signed_in => {
                    let pending = account.request(Method::Post, DELETE_START_PATH, None);
                    panel.ask(Asked::DeleteCode, pending);
                }
                Some(_) => {
                    let pending = account.request(Method::Delete, ACCOUNT_PATH, None);
                    panel.ask(Asked::Delete, pending);
                }
                None => {}
            }
        }
        Step::DeleteCode => {
            let email = account.email().unwrap_or("your address").to_owned();
            text(
                ui,
                &format!("We sent a code to {email}. Type it to delete your account for good."),
            );
            let typed = field(ui, &mut panel.code, "123 456", 7, &mut panel.focus);
            let code = clean_code(&panel.code);
            let go = buttons(
                ui,
                &[
                    ("Delete account", code.is_some() && !busy, true),
                    ("Cancel", true, false),
                ],
            );
            match go.or(typed
                .filter(|_| code.is_some() && !busy)
                .map(|()| "Delete account"))
            {
                Some("Delete account") => {
                    let json = serde_json::json!({ "code": code.unwrap_or_default() }).to_string();
                    let pending = account.request(Method::Delete, ACCOUNT_PATH, Some(json));
                    panel.ask(Asked::Delete, pending);
                }
                Some(_) => panel.go(Step::Overview),
                None => {}
            }
        }
    }
}

fn overview(ui: &mut egui::Ui, panel: &mut AccountPanel, account: &mut Account) {
    let busy = panel.busy();
    let known = matches!(account.standing, Standing::Known(_));
    let enabled = known && !busy;
    let section = |ui: &mut egui::Ui, label: &str| {
        ui.add_space(6.);
        let (r, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 28.), egui::Sense::hover());
        heading(ui, r, label, 1., false);
    };
    ui.vertical_centered(|ui| {
        if let Some(email) = account.email() {
            ui.label(egui::RichText::new(email).size(19.).color(TEXT));
            say(ui, "Your match history follows you across devices.", MUTED);
        } else {
            let note = match account.standing {
                Standing::Unknown => "Checking your account…",
                Standing::Unreachable => {
                    "Your single-player matches will sync when the server is reachable."
                }
                Standing::Off => "The server is not keeping accounts right now.",
                Standing::Known(_) => SIGN_IN_WHY,
            };
            text(ui, note);
        }
    });
    if account.email().is_some() {
        section(ui, "Sessions");
        if let Some(word) = buttons(
            ui,
            &[
                ("Sign out", enabled, false),
                ("Sign out everywhere", enabled, false),
            ],
        ) {
            panel.go(Step::SignOut {
                everywhere: word == "Sign out everywhere",
            });
        }
    } else if known {
        ui.vertical_centered(|ui| {
            let button = flow_button(
                ui,
                "Sign in with email",
                BUTTON,
                true,
                account.can_sign_in() && !busy,
            );
            if !account.can_sign_in() {
                button.on_hover_text("Signing in isn't available right now.");
            } else if button.clicked() {
                panel.email.clear();
                panel.go(Step::SignInAddress);
            }
        });
    } else if !busy && !matches!(account.standing, Standing::Unknown) {
        ui.vertical_centered(|ui| {
            if flow_button(ui, "Try again", BUTTON, false, true).clicked() {
                account.refresh();
            }
        });
    }
    section(ui, "Your data");
    let data = [
        ("Change address", enabled, false),
        ("Download my data", enabled, false),
    ];
    let row = if account.email().is_some() {
        &data[..]
    } else {
        &data[1..]
    };
    match buttons(ui, row) {
        Some("Change address") => {
            panel.email.clear();
            panel.go(Step::ChangeAddress);
        }
        Some("Download my data") => {
            let pending = account.request(Method::Get, EXPORT_PATH, None);
            panel.ask(Asked::Export, pending);
        }
        _ => {}
    }
    ui.add_space(4.);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 18.;
        for (label, page) in [("Privacy", "privacy"), ("Terms", "terms")] {
            if ui
                .link(
                    egui::RichText::new(label)
                        .size(16.)
                        .color(palette::GOLD_BRIGHT),
                )
                .clicked()
            {
                open_site_page(ui.ctx(), page);
            }
        }
        if enabled {
            let remove = egui::RichText::new("Delete account")
                .size(16.)
                .color(palette::DANGER);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.link(remove).clicked() {
                    panel.go(Step::Delete);
                }
            });
        }
    });
    if account.standing == Standing::Unreachable && panel.problem.is_none() {
        panel.problem = Some(UNREACHABLE.to_owned());
    }
}

fn say(ui: &mut egui::Ui, words: &str, color: egui::Color32) {
    ui.label(egui::RichText::new(words).size(13.5).color(color));
}

fn text(ui: &mut egui::Ui, words: &str) {
    ui.label(
        egui::RichText::new(words)
            .size(14.5)
            .color(palette::PARCHMENT),
    );
}

fn label(ui: &mut egui::Ui, words: &str) {
    ui.label(
        egui::RichText::new(words)
            .size(13.0)
            .color(palette::PARCHMENT_DIM),
    );
}

/// A line to type in; `Some` when Enter was pressed in it.
fn field(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    most: usize,
    focus: &mut bool,
) -> Option<()> {
    let edit = ui.add_sized(
        egui::vec2(ui.available_width(), FIELD_HEIGHT),
        egui::TextEdit::singleline(value)
            .char_limit(most)
            .hint_text(hint)
            .font(egui::FontId::proportional(16.0)),
    );
    if std::mem::take(focus) {
        edit.request_focus();
    }
    (edit.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))).then_some(())
}

/// The narrowest a button in a row of them is: a row with less room for
/// each is stacked instead.
const NARROWEST_IN_A_ROW: f32 = 118.0;

/// Buttons in a row, centred: (label, enabled, primary). The one clicked.
fn buttons<'a>(ui: &mut egui::Ui, row: &[(&'a str, bool, bool)]) -> Option<&'a str> {
    let mut clicked = None;
    let gap = 10.0;
    let count = row.len() as f32;
    let room = ui.available_width();
    let size = egui::vec2(((room - gap * (count - 1.0)) / count).min(230.0), 36.0);
    if size.x < NARROWEST_IN_A_ROW
        || row.iter().any(|(word, _, _)| {
            let font = size.y * 0.41;
            let label = theme::display_galley(ui, word, font, font * 0.1, TEXT);
            label.size().x + 12. > size.x
        })
    {
        let size = egui::vec2(room.min(312.), 36.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            for &(word, enabled, primary) in row {
                let button = flow_button(ui, word, size, primary, enabled);
                if button.clicked() {
                    clicked = Some(word);
                }
            }
        });
        return clicked;
    }
    let width = count * size.x + (count - 1.0) * gap;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
        for &(word, enabled, primary) in row {
            let button = flow_button(ui, word, size, primary, enabled);
            if button.clicked() {
                clicked = Some(word);
            }
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_policy_pages_are_the_websites() {
        let privacy = site_page("privacy");
        if cfg!(target_arch = "wasm32") {
            assert_eq!(privacy, "../privacy/");
        } else {
            assert_eq!(privacy, "https://rise-of-empires.com/privacy/");
        }
    }

    #[test]
    fn esc_never_gives_up_a_code_on_its_way() {
        assert_eq!(esc_at(Step::Overview), Esc::Close);
        for step in [
            Step::SignInAddress,
            Step::ChangeAddress,
            Step::SignOut { everywhere: false },
            Step::SignOut { everywhere: true },
            Step::Delete,
        ] {
            assert_eq!(esc_at(step), Esc::Back, "{step:?}");
        }
        for step in [Step::SignInCode, Step::ChangeCodes, Step::DeleteCode] {
            assert_eq!(esc_at(step), Esc::Stay, "{step:?}");
        }
    }

    #[test]
    fn the_menu_names_the_profile_by_the_address_signed_in() {
        let mut account = Account::load_or_make();
        assert_eq!(account_label(&account), "Profile");
        // A guest's matches are on the page too, so it is named for them.
        account.told(AccountInfo {
            signin: true,
            ..AccountInfo::default()
        });
        assert_eq!(account_label(&account), "Profile");
        account.told(AccountInfo {
            email: Some("ada@example.com".to_owned()),
            signin: true,
            ..AccountInfo::default()
        });
        assert_eq!(account_label(&account), "ada@example.com");
        account.standing = Standing::Unreachable;
        assert_eq!(account_label(&account), "Profile");
    }
}
