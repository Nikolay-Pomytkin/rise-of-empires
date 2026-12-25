//! This copy of the game's account on the game's server
//! (`docs/accounts-plan.md`): its key, where the key is kept, and what the
//! server says of the account.
//!
//! Every copy has an account without asking for one: a guest's, made on
//! the server the first time there is something to keep (a match). Its key
//! is 256 random bits, made on the first run and kept apart from the
//! settings, so that the Defaults button and a settings file passed around
//! never touch it: `account.ron` beside `settings.ron` on desktop, and
//! `rise-rts.account` in the browser's storage, where the website's sign-in
//! page reads it too (`site/signin/`). The server keeps only its SHA-256.
//!
//! The key goes to the game's own server only (`net::DEFAULT_SERVER_URL`),
//! never to an address a player typed in: matches played there are not
//! kept to the account. Signing out throws the key away and starts a new,
//! empty guest.

use bevy::prelude::*;
use protocol::history::{AccountInfo, DeviceKey, ACCOUNT_PATH};

use crate::http::{self, Method, Pending, Request, UNREACHABLE};
use crate::net::DEFAULT_SERVER_URL;

/// Where the browser keeps the key. The website's sign-in page reads it.
#[cfg(target_arch = "wasm32")]
pub const KEY_STORAGE: &str = "rise-rts.account";
/// The browser game's note of a sign-in it has asked a code for: the
/// address, the server and when, for the website's page to finish from the
/// emailed link (`site/signin/`), which takes the note away once it has.
/// It is kept for as long as the code works, whatever the player does in
/// the game meanwhile (leaves the Profile page, shuts the account panel or
/// goes back from the code), so the link signs in whenever it is opened in
/// time.
#[cfg(target_arch = "wasm32")]
pub const SIGNIN_NOTE: &str = "rise-rts.signin";
/// Seconds between looks at whether the website's page has finished a
/// sign-in.
#[cfg(target_arch = "wasm32")]
const NOTE_LOOK_SECONDS: f32 = 1.5;
/// How long a note of a sign-in is kept: as long as the code the server
/// sent works (its `CODE_MINUTES`). The website's page goes by the same
/// ten minutes.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const NOTE_KEPT_SECONDS: u64 = 600;

/// What the browser's storage holds of a sign-in asked for.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Note {
    /// Nothing: none was asked for, or the website's page finished it and
    /// took the note away.
    Gone,
    /// A note whose code still works.
    Fresh,
    /// A note whose code works no longer, or that can't be read.
    Stale,
}

/// Read a note of a sign-in, as the storage holds it, `now` (seconds since
/// 1970).
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn read_note(text: Option<&str>, now: u64) -> Note {
    let Some(text) = text else {
        return Note::Gone;
    };
    let at = serde_json::from_str::<serde_json::Value>(text)
        .ok()
        .and_then(|note| note.get("at")?.as_u64());
    match at {
        Some(at) if now.saturating_sub(at) < NOTE_KEPT_SECONDS => Note::Fresh,
        _ => Note::Stale,
    }
}

/// The note in this browser's storage, now.
#[cfg(target_arch = "wasm32")]
fn note_now() -> Note {
    let text = local_storage().and_then(|storage| storage.get_item(SIGNIN_NOTE).ok().flatten());
    read_note(text.as_deref(), crate::save_load::now_seconds())
}

/// The game's server over HTTP, from its WebSocket's address:
/// `wss://host/ws` is `https://host`.
pub fn api_base(server: &str) -> Option<String> {
    let (scheme, rest) = if let Some(rest) = server.strip_prefix("wss://") {
        ("https://", rest)
    } else if let Some(rest) = server.strip_prefix("ws://") {
        ("http://", rest)
    } else {
        return None;
    };
    let host = rest.trim_end_matches('/');
    let host = host.strip_suffix("/ws").unwrap_or(host);
    (!host.is_empty() && !host.contains('/')).then(|| format!("{scheme}{host}"))
}

/// `path` on the game's own server.
pub fn api_url(path: &str) -> Option<String> {
    api_base(DEFAULT_SERVER_URL).map(|base| format!("{base}{path}"))
}

/// What the server says of the account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Standing {
    /// Not asked yet, or the answer is on its way.
    Unknown,
    Known(AccountInfo),
    /// The server keeps no accounts (it runs without a database).
    Off,
    /// The server could not be reached.
    Unreachable,
}

/// This copy's account.
#[derive(Resource)]
pub struct Account {
    key: DeviceKey,
    /// What the server said when last asked.
    pub standing: Standing,
    asking: Option<Pending>,
    /// The browser game has asked for a code, which the website's page may
    /// hand in from the emailed link; seconds until it looks again whether
    /// the page has.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    waiting_on_link: Option<f32>,
}

impl Account {
    /// The key kept, or a new one, kept for next time.
    pub(crate) fn load_or_make() -> Self {
        let key = store::read().unwrap_or_else(|| {
            let key = new_key();
            store::write(&key);
            key
        });
        Self::with_key(key)
    }

    #[allow(unused_mut)]
    fn with_key(key: DeviceKey) -> Self {
        let mut account = Self {
            key,
            standing: Standing::Unknown,
            asking: None,
            waiting_on_link: None,
        };
        // A code asked for before the page was loaded again may still be
        // handed in by the emailed link.
        #[cfg(target_arch = "wasm32")]
        match note_now() {
            Note::Fresh => account.waiting_on_link = Some(NOTE_LOOK_SECONDS),
            Note::Stale => forget_signin_note(),
            Note::Gone => {}
        }
        account
    }

    pub fn key(&self) -> &DeviceKey {
        &self.key
    }

    /// SHA-256 of the key, as hexadecimal: what a usage report may carry.
    /// Never the key itself.
    pub fn key_hash_hex(&self) -> String {
        self.key.key_hash_hex()
    }

    /// The address, when signed in.
    pub fn email(&self) -> Option<&str> {
        match &self.standing {
            Standing::Known(info) => info.email.as_deref(),
            _ => None,
        }
    }

    /// Whether the server can send sign-in codes.
    pub fn can_sign_in(&self) -> bool {
        matches!(&self.standing, Standing::Known(info) if info.signin)
    }

    /// Whether to suggest signing in: to a guest, while the server can send
    /// the codes.
    pub fn suggest_sign_in(&self) -> bool {
        matches!(&self.standing, Standing::Known(info) if info.email.is_none() && info.signin)
    }

    /// A request to the game's server for this account.
    pub fn request(&self, method: Method, path: &str, json: Option<String>) -> Pending {
        match api_url(path) {
            Some(url) => http::send(Request {
                method,
                url,
                bearer: Some(self.key.bearer()),
                json,
            }),
            None => Pending::failed(UNREACHABLE),
        }
    }

    /// Ask the server again what it says of the account.
    pub fn refresh(&mut self) {
        if self.asking.is_none() {
            self.asking = Some(self.request(Method::Get, ACCOUNT_PATH, None));
        }
    }

    /// The server has said: signed in, or the address changed.
    pub fn told(&mut self, info: AccountInfo) {
        self.standing = Standing::Known(info);
    }

    /// Start over as a new, empty guest: after signing out, or deleting the
    /// account. The old key is thrown away.
    pub fn start_over(&mut self) {
        self.key = new_key();
        store::write(&self.key);
        self.standing = Standing::Unknown;
        self.asking = None;
        self.waiting_on_link = None;
        forget_signin_note();
        self.refresh();
    }

    /// The browser game has asked for a code to `email`: leave a note for
    /// the website's page, which finishes the sign-in from the emailed link
    /// in this browser, and watch for it to go. The note stays until the
    /// sign-in is finished, another code is asked for or the code is too
    /// old to work: leaving the Profile page or shutting the account panel
    /// doesn't take it away.
    pub fn await_link(&mut self, email: &str) {
        #[cfg(target_arch = "wasm32")]
        {
            let Some(server) = api_base(DEFAULT_SERVER_URL) else {
                return;
            };
            let note = serde_json::json!({
                "email": email,
                "server": server,
                "at": crate::save_load::now_seconds(),
            });
            if let Some(storage) = local_storage() {
                let _ = storage.set_item(SIGNIN_NOTE, &note.to_string());
                self.waiting_on_link = Some(NOTE_LOOK_SECONDS);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = email;
    }

    /// The code was typed in and taken: the sign-in is finished, with
    /// nothing left for the emailed link to do.
    pub fn stop_awaiting_link(&mut self) {
        self.waiting_on_link = None;
        forget_signin_note();
    }
}

/// Where the desktop game keeps the key: other files of the account's go
/// beside it.
#[cfg(all(not(target_arch = "wasm32"), not(test)))]
pub fn store_path() -> Option<std::path::PathBuf> {
    store::path()
}

/// Take the browser game's note of a sign-in away.
fn forget_signin_note() {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = local_storage() {
        let _ = storage.remove_item(SIGNIN_NOTE);
    }
}

#[cfg(target_arch = "wasm32")]
fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// 256 random bits from the system: a key nobody can guess.
fn new_key() -> DeviceKey {
    let mut key = [0u8; 32];
    #[cfg(not(target_arch = "wasm32"))]
    let filled = getrandom::fill(&mut key).is_ok();
    #[cfg(target_arch = "wasm32")]
    let filled = web_sys::window()
        .and_then(|window| window.crypto().ok())
        .is_some_and(|crypto| crypto.get_random_values_with_u8_array(&mut key).is_ok());
    if !filled {
        // No system randomness: this is still unguessable from outside,
        // if weaker.
        for chunk in key.chunks_mut(8) {
            chunk.copy_from_slice(&crate::game_state::random_u64().to_le_bytes());
        }
    }
    DeviceKey(key)
}

/// Where the key is kept.
pub(crate) mod store {
    use super::DeviceKey;

    /// The file's layout on desktop.
    #[cfg(not(target_arch = "wasm32"))]
    #[derive(serde::Serialize, serde::Deserialize)]
    struct Kept {
        key: String,
    }

    /// The key in the file's text.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn parse(text: &str) -> Option<DeviceKey> {
        let kept: Kept = ron::from_str(text).ok()?;
        DeviceKey::from_hex(&kept.key)
    }

    /// Beside `settings.ron`. `RISE_ACCOUNT_FILE` puts it elsewhere: a
    /// second copy on one machine, to try signing in from two.
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn path() -> Option<std::path::PathBuf> {
        if let Some(path) = std::env::var_os("RISE_ACCOUNT_FILE") {
            return Some(path.into());
        }
        Some(dirs::config_dir()?.join("rise-rts").join("account.ron"))
    }

    /// Tests touch no file.
    #[cfg(test)]
    pub fn read() -> Option<DeviceKey> {
        Some(DeviceKey([7; 32]))
    }

    #[cfg(test)]
    pub fn write(_key: &DeviceKey) {}

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn read() -> Option<DeviceKey> {
        parse(&std::fs::read_to_string(path()?).ok()?)
    }

    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    pub fn write(key: &DeviceKey) {
        let Some(path) = path() else {
            return;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let kept = Kept { key: key.to_hex() };
        let Ok(text) = ron::ser::to_string_pretty(&kept, ron::ser::PrettyConfig::default()) else {
            return;
        };
        if let Err(err) = write_private(&path, &text) {
            bevy::log::warn!("Could not keep the account's key: {err}");
        }
    }

    /// Readable by this user alone, where the system has such a thing.
    #[cfg(all(not(target_arch = "wasm32"), not(test)))]
    fn write_private(path: &std::path::Path, text: &str) -> std::io::Result<()> {
        #[cfg(unix)]
        {
            use std::io::Write;
            use std::os::unix::fs::OpenOptionsExt;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(path)?;
            file.write_all(text.as_bytes())
        }
        #[cfg(not(unix))]
        {
            std::fs::write(path, text)
        }
    }

    /// The browser keeps the bare key, as the website's sign-in page reads
    /// it.
    #[cfg(all(target_arch = "wasm32", not(test)))]
    pub fn read() -> Option<DeviceKey> {
        let text = super::local_storage()?
            .get_item(super::KEY_STORAGE)
            .ok()
            .flatten()?;
        DeviceKey::from_hex(&text)
    }

    #[cfg(all(target_arch = "wasm32", not(test)))]
    pub fn write(key: &DeviceKey) {
        if let Some(storage) = super::local_storage() {
            let _ = storage.set_item(super::KEY_STORAGE, &key.to_hex());
        }
    }
}

pub struct AccountPlugin;

impl Plugin for AccountPlugin {
    fn build(&self, app: &mut App) {
        let mut account = Account::load_or_make();
        // What the corner of the main menu shows: guest, or the address.
        account.refresh();
        app.insert_resource(account)
            .add_systems(Update, (hear_the_server, watch_for_the_link));
    }
}

/// Take in the server's answer about the account.
fn hear_the_server(mut account: ResMut<Account>) {
    let Some(outcome) = account.asking.as_ref().and_then(Pending::take) else {
        return;
    };
    account.asking = None;
    account.standing = match outcome {
        Ok(answer) if answer.ok() => match answer.json::<AccountInfo>() {
            Some(info) => Standing::Known(info),
            None => Standing::Unreachable,
        },
        Ok(answer) if answer.refusal().code == "off" => Standing::Off,
        _ => Standing::Unreachable,
    };
}

/// The browser game: once the website's page has taken the note of a
/// sign-in away, it has finished it, so ask the server. A note whose code
/// works no longer is thrown away. This goes on whether or not the Account
/// panel is open.
#[allow(unused_mut, unused_variables)]
fn watch_for_the_link(time: Res<Time>, mut account: ResMut<Account>) {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(wait) = account.waiting_on_link else {
            return;
        };
        let wait = wait - time.delta_secs();
        if wait > 0.0 {
            account.waiting_on_link = Some(wait);
            return;
        }
        match note_now() {
            Note::Fresh => account.waiting_on_link = Some(NOTE_LOOK_SECONDS),
            Note::Gone => {
                account.waiting_on_link = None;
                account.refresh();
            }
            Note::Stale => {
                account.waiting_on_link = None;
                forget_signin_note();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_api_is_the_servers_own_address_over_http() {
        assert_eq!(
            api_base("wss://server.rise-of-empires.com/ws").as_deref(),
            Some("https://server.rise-of-empires.com")
        );
        assert_eq!(
            api_base("ws://127.0.0.1:8080/ws/").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(
            api_base("ws://127.0.0.1:8080").as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(api_base("https://example.com/ws"), None);
        assert_eq!(api_base("wss://"), None);
        assert_eq!(api_base("wss://host/other/ws"), None);
    }

    #[test]
    fn a_note_of_a_sign_in_is_good_for_as_long_as_its_code() {
        let note = r#"{"email":"ada@example.com","server":"https://example.com","at":1000}"#;
        assert_eq!(read_note(None, 1_000), Note::Gone);
        assert_eq!(read_note(Some(note), 1_000), Note::Fresh);
        assert_eq!(
            read_note(Some(note), 1_000 + NOTE_KEPT_SECONDS - 1),
            Note::Fresh
        );
        assert_eq!(
            read_note(Some(note), 1_000 + NOTE_KEPT_SECONDS),
            Note::Stale
        );
        // A clock set back since: still good, until its ten minutes pass.
        assert_eq!(read_note(Some(note), 900), Note::Fresh);
        // One that can't be read, or says nothing of when, is thrown away.
        assert_eq!(read_note(Some("not a note"), 1_000), Note::Stale);
        assert_eq!(
            read_note(Some(r#"{"email":"ada@example.com"}"#), 1_000),
            Note::Stale
        );
    }

    #[test]
    fn the_key_hash_is_hex_and_not_the_key() {
        let account = Account::load_or_make();
        let hash = account.key_hash_hex();
        assert_eq!(hash.len(), 64);
        assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(hash, account.key().key_hash_hex());
        assert_ne!(hash, account.key().to_hex());
    }

    #[test]
    fn a_new_key_is_new_every_time() {
        let (one, two) = (new_key(), new_key());
        assert_ne!(one.0, two.0);
        assert_ne!(one.0, [0; 32]);
    }

    #[test]
    fn only_a_guest_is_asked_to_sign_in_and_only_when_it_can() {
        let mut account = Account::load_or_make();
        assert!(!account.suggest_sign_in(), "nothing known yet");
        account.told(AccountInfo {
            signin: true,
            ..AccountInfo::default()
        });
        assert!(account.suggest_sign_in());
        account.told(AccountInfo::default());
        assert!(!account.suggest_sign_in(), "the server can't send codes");
        account.told(AccountInfo {
            email: Some("ada@example.com".to_owned()),
            signin: true,
            ..AccountInfo::default()
        });
        assert!(!account.suggest_sign_in(), "signed in already");
        account.standing = Standing::Unreachable;
        assert!(!account.suggest_sign_in());
    }

    #[test]
    fn starting_over_throws_the_key_away() {
        let mut account = Account::load_or_make();
        let before = account.key().0;
        account.told(AccountInfo {
            email: Some("ada@example.com".to_owned()),
            since: Some(1),
            signin: true,
        });
        assert_eq!(account.email(), Some("ada@example.com"));
        assert!(account.can_sign_in());
        account.start_over();
        assert_ne!(account.key().0, before);
        assert_eq!(account.email(), None);
        assert_eq!(account.standing, Standing::Unknown);
    }
}
