//! Tells the player when a newer version of the game is out.
//!
//! Managed direct downloads check a signed Velopack channel. Other native
//! builds retain the manual GitHub link. Only the main menu can initiate
//! a restart and only after an explicit click.
//!
//! The browser game is the newest when its page is loaded, and then stays as
//! it was too, for as long as the page is open. Meanwhile a newer one may go
//! online: the website no longer has the art of the old one, and the server
//! turns it away. So a page that has been open for a while looks now and
//! then, while the player is in the main menu, which program the website
//! starts ([`program_in`]). If it is another than this one, the menu offers
//! to load the page again. That is never done unasked.

use std::sync::{Arc, OnceLock};

use bevy::prelude::*;
use bevy_egui::egui;

use crate::settings::Settings;

#[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
pub(crate) mod managed;

/// Even a custom server can only supply a protocol number, never an update URL.
#[cfg(not(target_arch = "wasm32"))]
pub fn request_multiplayer(ctx: &egui::Context, _required: u16) {
    #[cfg(feature = "native-updater")]
    if managed::enabled() {
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("multiplayer_update"), _required));
        return;
    }
    get(ctx);
}

/// The latest release's page, with the downloads: what the notice opens, and
/// what the check asks for.
#[cfg(not(target_arch = "wasm32"))]
const DOWNLOAD_URL: &str = "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases/latest";

/// What the button beside a server's refusal says ([`get`]).
#[cfg(target_arch = "wasm32")]
pub const GET: &str = "Reload";

/// Take the player to the newer version: to its download, or in the browser
/// by loading the page again.
pub fn get(ctx: &egui::Context) {
    #[cfg(not(target_arch = "wasm32"))]
    ctx.open_url(egui::OpenUrl::new_tab(DOWNLOAD_URL));
    #[cfg(target_arch = "wasm32")]
    {
        let _ = ctx;
        if let Some(window) = web_sys::window() {
            let _ = window.location().reload();
        }
    }
}

/// A version of the game: major, minor, patch.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    /// The version this is. (`None` only if the workspace's version were
    /// ever not major.minor.patch, which a test below refuses.)
    pub fn current() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION"))
    }

    /// From `0.2.0`, or from a release's tag, `v0.2.0`. Anything else (a
    /// pre-release, say) is not a version to tell players about.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut next = || parts.next()?.parse().ok();
        let version = Self(next()?, next()?, next()?);
        parts.next().is_none().then_some(version)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

/// The version in the address GitHub sends `releases/latest` on to, which
/// ends `/releases/tag/v0.2.0`. A repository with no release yet is sent to
/// `/releases`, which has none.
#[cfg(not(target_arch = "wasm32"))]
fn version_in(address: &str) -> Option<Version> {
    let (_, tag) = address.rsplit_once("/releases/tag/")?;
    Version::parse(tag.split(['/', '?', '#']).next()?)
}

/// What the check has found.
#[derive(Resource, Default)]
pub struct UpdateNotice {
    #[cfg(all(feature = "native-updater", not(target_arch = "wasm32")))]
    pub(crate) managed: managed::Updater,
    /// Filled in by the thread that asks: the latest release's version, or
    /// `None` if it couldn't be had. `None` out here until the check starts.
    answer: Option<Arc<OnceLock<Option<Version>>>>,
    /// In the browser: the website has another program now than the one this
    /// page started.
    page_is_old: bool,
}

impl UpdateNotice {
    /// The latest release's version, if the check has it.
    fn latest(&self) -> Option<Version> {
        *self.answer.as_ref()?.get()?
    }

    /// The version to tell the player about: a release newer than this
    /// game, while their settings ask to hear of one.
    pub fn newer(&self, settings: &Settings) -> Option<Version> {
        let current = Version::current()?;
        self.latest()
            .filter(|latest| settings.check_for_updates && *latest > current)
    }

    /// What the main menu's button says while there is a newer version to
    /// [`get`], and what it says of itself when pointed at.
    pub fn offer(&self, settings: &Settings) -> Option<(String, &'static str)> {
        if self.page_is_old {
            return Some((
                "Reload for a new version".to_owned(),
                "A newer version of Rise of Empires is online.\n\
                 Your saved matches and settings stay as they are.",
            ));
        }
        let version = self.newer(settings)?;
        Some((
            format!("Download version {version}"),
            "A newer version of Rise of Empires is out.\n\
             Opens its page in your browser.",
        ))
    }
}

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpdateNotice>();
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, check);
        #[cfg(target_arch = "wasm32")]
        app.add_systems(
            Update,
            look_at_the_website.run_if(in_state(crate::game_state::GameState::MainMenu)),
        );
    }
}

/// How long a page is taken for the newest, in seconds, from when it was
/// loaded and from each look at the website.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
const LOOK_AFTER_SECONDS: f64 = 300.0;

/// The program a page of the website starts: the name of its script, which
/// Trunk gives a hash of what is in it (`client-1f0c2e….js`). `None` for a
/// page that starts none, such as the one a website may send in place of
/// what it doesn't have.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
fn program_in(page: &str) -> Option<&str> {
    page.split(['"', '\'', ' ', '>'])
        .filter(|word| word.ends_with(".js"))
        .filter_map(|word| word.rsplit('/').next())
        .find(|name| name.starts_with("client-"))
}

/// Look now and then whether the website still starts the program that runs
/// here.
#[cfg(target_arch = "wasm32")]
fn look_at_the_website(
    time: Res<Time<Real>>,
    mut update: ResMut<UpdateNotice>,
    mut looked: Local<f64>,
    mut asking: Local<Option<crate::http::Pending>>,
) {
    use crate::http::{send, Method, Request};

    if update.page_is_old {
        return;
    }
    if let Some(answer) = asking.as_ref().and_then(|asking| asking.take()) {
        *asking = None;
        let page = answer.ok().filter(|answer| answer.ok());
        let page = page.and_then(|page| String::from_utf8(page.body).ok());
        let theirs = page.as_deref().and_then(program_in);
        let ours = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|page| page.query_selector("link[rel=modulepreload]").ok()?)
            .and_then(|link| link.get_attribute("href"));
        let ours = ours.as_deref().and_then(program_in);
        update.page_is_old = theirs.is_some() && ours.is_some() && theirs != ours;
    }
    let now = time.elapsed_secs_f64();
    if asking.is_none() && now >= *looked + LOOK_AFTER_SECONDS {
        *looked = now;
        let path = web_sys::window().and_then(|window| window.location().pathname().ok());
        *asking = path.map(|url| {
            send(Request {
                method: Method::Get,
                url,
                bearer: None,
                json: None,
            })
        });
    }
}

/// Ask once: at startup, or when the player first switches the check on.
#[cfg(not(target_arch = "wasm32"))]
fn check(settings: Res<Settings>, mut update: ResMut<UpdateNotice>) {
    #[cfg(feature = "native-updater")]
    if managed::enabled() {
        update.managed.poll(&settings);
        return;
    }
    if update.answer.is_some() || !settings.check_for_updates {
        return;
    }
    let answer = Arc::new(OnceLock::new());
    update.answer = Some(answer.clone());
    // For trying the notice against a stand-in for GitHub.
    let url = std::env::var("RISE_UPDATE_URL").unwrap_or_else(|_| DOWNLOAD_URL.to_owned());
    let asking = std::thread::Builder::new()
        .name("update check".to_owned())
        .spawn(move || {
            let _ = answer.set(ask(&url));
        });
    if let Err(err) = asking {
        warn!("Could not start the check for a newer version: {err}");
    }
}

/// The latest release's version, from where `url` redirects to.
#[cfg(not(target_arch = "wasm32"))]
fn ask(url: &str) -> Option<Version> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(10)))
        // The redirect is the answer: read it, don't follow it.
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent(concat!("RiseOfEmpires/", env!("CARGO_PKG_VERSION")))
        .build()
        .into();
    let response = match agent.get(url).call() {
        Ok(response) => response,
        Err(err) => {
            info!("Could not check for a newer version: {err}");
            return None;
        }
    };
    let address = response.headers().get("location")?.to_str().ok()?;
    let latest = version_in(address);
    if let Some(latest) = latest {
        info!(
            "The latest release is {latest}; this is {}",
            env!("CARGO_PKG_VERSION")
        );
    }
    latest
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_numbers_and_tags() {
        assert_eq!(Version::parse("0.2.0"), Some(Version(0, 2, 0)));
        assert_eq!(Version::parse("v1.12.3"), Some(Version(1, 12, 3)));
        assert_eq!(Version::parse(" v0.2.0\n"), Some(Version(0, 2, 0)));
        for odd in ["", "v", "0.2", "0.2.0.1", "0.2.x", "0.2.0-beta", "latest"] {
            assert_eq!(Version::parse(odd), None, "{odd:?}");
        }
        // This build has one, and it is written the way it was read.
        let current = Version::current().expect("the workspace version is major.minor.patch");
        assert_eq!(current.to_string(), env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn versions_compare_by_number_not_by_text() {
        let version = |text| Version::parse(text).unwrap();
        assert!(version("0.10.0") > version("0.9.0"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version("0.2.1") > version("0.2.0"));
        assert_eq!(version("v0.2.0"), version("0.2.0"));
    }

    #[test]
    fn the_latest_version_is_read_from_where_github_points() {
        let page = "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases/tag/v0.2.0";
        assert_eq!(version_in(page), Some(Version(0, 2, 0)));
        assert_eq!(
            version_in("/someone/game/releases/tag/v1.4.10?x=1"),
            Some(Version(1, 4, 10))
        );
        // No release yet, a tag that isn't a version, or another page.
        for other in [
            "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases",
            "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases/tag/nightly",
            "https://github.com/login",
            "",
        ] {
            assert_eq!(version_in(other), None, "{other:?}");
        }
    }

    #[test]
    fn only_a_newer_release_is_worth_a_notice_and_only_if_wanted() {
        let found = |latest: Option<Version>| {
            let answer = Arc::new(OnceLock::new());
            answer.set(latest).unwrap();
            UpdateNotice {
                answer: Some(answer),
                ..UpdateNotice::default()
            }
        };
        let settings = Settings::default();
        assert!(settings.check_for_updates);
        let current = Version::current().unwrap();
        let newer = Version(current.0, current.1, current.2 + 1);

        assert_eq!(found(Some(newer)).newer(&settings), Some(newer));
        // The same version, an older one, or no answer: nothing to say.
        assert_eq!(found(Some(current)).newer(&settings), None);
        assert_eq!(found(Some(Version(0, 0, 0))).newer(&settings), None);
        assert_eq!(found(None).newer(&settings), None);
        assert_eq!(UpdateNotice::default().newer(&settings), None);
        // Still being asked.
        let asking = UpdateNotice {
            answer: Some(Arc::new(OnceLock::new())),
            ..UpdateNotice::default()
        };
        assert_eq!(asking.newer(&settings), None);
        // Switched off after the answer came: the notice goes.
        let unwanted = Settings {
            check_for_updates: false,
            ..Settings::default()
        };
        assert_eq!(found(Some(newer)).newer(&unwanted), None);

        // And what the main menu makes of it.
        let (label, _) = found(Some(newer)).offer(&settings).expect("a button");
        assert_eq!(label, format!("Download version {newer}"));
        assert_eq!(found(Some(newer)).offer(&unwanted), None);
        assert_eq!(found(Some(current)).offer(&settings), None);
    }

    #[test]
    fn the_whole_way_from_a_release_to_the_notice() {
        // GitHub's part, played by something on this machine.
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let url = format!("http://{}/releases/latest", listener.local_addr().unwrap());
        let github = std::thread::spawn(move || {
            let (mut asked, _) = listener.accept().expect("asked");
            let mut request = [0; 1024];
            let read = asked.read(&mut request).unwrap_or(0);
            asked
                .write_all(
                    b"HTTP/1.1 302 Found\r\nLocation: https://example.com/someone/game/releases/tag/v99.1.0\r\n\
                      Content-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .expect("answered");
            String::from_utf8_lossy(&request[..read]).into_owned()
        });
        assert_eq!(ask(&url), Some(Version(99, 1, 0)));
        assert!(github.join().unwrap().starts_with("GET /releases/latest "));
        // Nobody there: nothing to say, and no harm done.
        assert_eq!(ask("http://127.0.0.1:9/releases/latest"), None);
    }

    #[test]
    fn a_page_left_open_knows_its_program_from_another() {
        // As Trunk writes the page, and as the build cuts the program up.
        let page = |hash: &str| {
            format!(
                r#"<link rel="modulepreload" href="/play/client-{hash}.js" crossorigin="anonymous">
                <script type="module">
                import init, * as bindings from '/play/client-{hash}.js';
                const wasm = await init({{ module_or_path: '/play/client-{hash}_bg.wasm' }});
                </script>"#
            )
        };
        let (old, new) = (page("123abc"), page("456def"));
        assert_eq!(program_in(&old), Some("client-123abc.js"));
        assert_ne!(program_in(&old), program_in(&new));
        assert_eq!(program_in("/play/client-123abc.js"), program_in(&old));
        // The landing page, or an error's: no program, so no news either.
        for other in [
            "",
            "<script src=\"/downloads.js\" defer></script>",
            "Not found",
        ] {
            assert_eq!(program_in(other), None, "{other}");
        }

        let mut notice = UpdateNotice::default();
        assert_eq!(notice.offer(&Settings::default()), None);
        notice.page_is_old = true;
        let (label, about) = notice.offer(&Settings::default()).expect("a button");
        assert!(label.contains("Reload") && about.contains("saved matches"));
    }
}
