//! Tells a desktop player when a newer version of the game is out.
//!
//! The browser game is always the newest. A downloaded one stays as it was
//! and falls behind, until one day it can't join a server. So the desktop
//! game asks GitHub once, when it starts, which release is the latest, and
//! if that is newer than itself the main menu says so, with a button that
//! opens the download in the player's browser. Nothing is downloaded or
//! installed here: that stays the player's to do.
//!
//! The question is one request for the releases' `latest` address, which
//! GitHub answers by pointing at the latest release's page; the tag that
//! address ends in is the version. It is asked on a thread of its own, and
//! an answer that doesn't come (no network, a proxy in the way) only means no
//! notice. The settings have a switch for it.

use std::sync::{Arc, OnceLock};

use bevy::prelude::*;

use crate::settings::Settings;

/// The latest release's page, with the downloads: what the notice opens, and
/// what the check asks for.
pub const DOWNLOAD_URL: &str =
    "https://github.com/Nikolay-Pomytkin/rise-of-empires/releases/latest";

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
    /// Filled in by the thread that asks: the latest release's version, or
    /// `None` if it couldn't be had. `None` out here until the check starts.
    answer: Option<Arc<OnceLock<Option<Version>>>>,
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
}

pub struct UpdatePlugin;

impl Plugin for UpdatePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UpdateNotice>();
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, check);
    }
}

/// Ask once: at startup, or when the player first switches the check on.
#[cfg(not(target_arch = "wasm32"))]
fn check(settings: Res<Settings>, mut update: ResMut<UpdateNotice>) {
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
        };
        assert_eq!(asking.newer(&settings), None);
        // Switched off after the answer came: the notice goes.
        let unwanted = Settings {
            check_for_updates: false,
            ..Settings::default()
        };
        assert_eq!(found(Some(newer)).newer(&unwanted), None);
    }
}
