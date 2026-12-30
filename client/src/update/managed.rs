//! Direct desktop installs. Only the worker touches the network and package
//! cache. Applying an update is a separate, explicit main-menu action.
mod feed;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, OnceLock,
    },
    thread::{self, JoinHandle},
};

use bevy::prelude::warn;
use velopack::{
    locator::{auto_locate_app_manifest, LocationContext},
    Error, UpdateCheck, UpdateInfo, UpdateManager,
};

use super::{Settings, Version};
use feed::{Release, Source};

const KEY: Option<&str> = option_env!("ROE_UPDATE_PUBLIC_KEY");

fn channel() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("win-x64"),
        ("macos", "x86_64" | "aarch64") => Some("osx-universal"),
        ("linux", "x86_64") => Some("linux-x64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        _ => None,
    }
}

// A manual tarball and cargo run must never try to replace themselves.
pub fn enabled() -> bool {
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(|| {
        KEY.is_some_and(|key| hex::decode(key).is_ok_and(|bytes| bytes.len() == 32))
            && installation().is_ok()
    })
}

fn installation() -> Result<(&'static str, PathBuf), Error> {
    let locator = auto_locate_app_manifest(LocationContext::FromCurrentExe)?;
    if let Some(channel) = channel() {
        if locator.get_manifest_channel() == channel
            && locator.get_manifest_id() == feed::ID
            && locator.get_manifest_version_full_string() == env!("CARGO_PKG_VERSION")
        {
            return Ok((channel, locator.get_packages_dir()));
        }
    }
    Err(Error::NotInstalled(
        "Unexpected package, channel or version".into(),
    ))
}

struct Offer {
    manager: UpdateManager,
    release: Release,
    info: Box<UpdateInfo>,
    path: PathBuf,
}

impl Offer {
    fn check(required: Option<u16>, progress: Arc<AtomicU8>) -> Result<Stage, Error> {
        let (channel, dir) = installation()?;
        let release = Release::fetch(channel, KEY.unwrap_or_default())?;
        if !Version::current().is_some_and(|v| release.usable(v, required)) {
            return Ok(if required.is_some() {
                Stage::Waiting
            } else {
                Stage::Quiet
            });
        }
        let manager = UpdateManager::new(
            Source {
                release: release.clone(),
                progress,
            },
            None,
            None,
        )?;
        Self::inspect(manager, dir, release)
    }

    fn inspect(manager: UpdateManager, dir: PathBuf, release: Release) -> Result<Stage, Error> {
        let UpdateCheck::UpdateAvailable(mut info) = manager.check_for_updates()? else {
            return Err(Error::Other("Package and release versions disagree".into()));
        };
        if !info.BaseRelease.as_ref().is_some_and(|base| {
            base.Version == env!("CARGO_PKG_VERSION") && release.can_patch(&base.Version)
        }) {
            info.BaseRelease = None;
            info.DeltasToTarget.clear();
        }
        let path = dir.join(&info.TargetFullRelease.FileName);
        let offer = Box::new(Self {
            manager,
            release,
            info,
            path,
        });
        if offer.path.is_file() && offer.valid() {
            Ok(Stage::Ready(offer))
        } else {
            Ok(Stage::Available(offer))
        }
    }

    fn valid(&self) -> bool {
        self.release
            .matches(&self.path, &self.info.TargetFullRelease)
            .unwrap_or(false)
    }

    fn download(mut self: Box<Self>) -> Result<Stage, Error> {
        // Velopack skips a target that already exists. Discard only this
        // release's known bad cache entry, never the installed base.
        if self.path.exists() && !self.valid() {
            std::fs::remove_file(&self.path)?;
        }
        self.manager.download_updates(&self.info, None)?;
        if self.valid() {
            return Ok(Stage::Ready(self));
        }
        if self.info.BaseRelease.is_some() {
            // A patch can succeed yet produce different contents. Try the
            // signed full package once, including when the base was damaged.
            std::fs::remove_file(&self.path)?;
            self.info.BaseRelease = None;
            self.info.DeltasToTarget.clear();
            self.manager.download_updates(&self.info, None)?;
            self.verify()?;
            return Ok(Stage::Ready(self));
        }
        Err(Error::InvalidPackage(
            "Downloaded files failed verification".into(),
        ))
    }

    fn verify(&self) -> Result<(), Error> {
        if !self.valid() {
            return Err(Error::InvalidPackage(
                "Staged files failed verification".into(),
            ));
        }
        Ok(())
    }

    fn restart(&self) -> Result<(), Error> {
        self.manager.wait_exit_then_apply_updates(
            &self.info.TargetFullRelease,
            false,
            true,
            std::iter::empty::<&str>(),
        )
    }
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Quiet,
    Checking,
    Available(Box<Offer>),
    Downloading,
    Ready(Box<Offer>),
    Verifying,
    Confirmed(Box<Offer>),
    Waiting,
    Failed,
}

#[derive(Default)]
pub struct Updater {
    stage: Stage,
    worker: Option<JoinHandle<Result<Stage, Error>>>,
    progress: Arc<AtomicU8>,
    required: Option<u16>,
    recheck: bool,
    deferred: bool,
    silent: bool,
}

#[derive(Clone, Copy)]
pub enum Action {
    Download,
    Restart,
    Retry,
    Later,
}

pub struct Notice {
    pub message: String,
    pub action: Option<(&'static str, Action)>,
    pub manual: bool,
    pub required: bool,
}

impl Updater {
    fn start(
        &mut self,
        stage: Stage,
        work: impl FnOnce() -> Result<Stage, Error> + Send + 'static,
    ) {
        debug_assert!(self.worker.is_none());
        self.stage = stage;
        self.progress.store(0, Ordering::Relaxed);
        match thread::Builder::new()
            .name("desktop update".into())
            .spawn(work)
        {
            Ok(worker) => self.worker = Some(worker),
            Err(err) => self.fail(err),
        }
    }

    fn fail(&mut self, err: impl std::fmt::Display) {
        warn!("Could not update the game: {err}");
        self.stage = Stage::Failed;
    }

    fn check(&mut self) {
        let required = self.required;
        let progress = self.progress.clone();
        self.start(Stage::Checking, move || Offer::check(required, progress));
    }

    pub fn multiplayer(&mut self, protocol: u16) {
        self.silent = false;
        self.required = Some(protocol);
        self.deferred = false;
        // An optional download can still be writing. Finish that operation
        // first, then rediscover the signed feed for this server.
        if self.worker.is_some() {
            self.recheck = true;
        } else {
            self.check();
        }
    }

    pub fn poll(&mut self, settings: &Settings) {
        if matches!(self.stage, Stage::Idle) && settings.check_for_updates {
            self.silent = true;
            self.check();
        }
        if self.worker.as_ref().is_some_and(|work| work.is_finished()) {
            let result = self.worker.take().unwrap().join();
            if std::mem::take(&mut self.recheck) {
                self.check();
                return;
            }
            match result {
                Ok(Ok(stage)) => self.stage = stage,
                Ok(Err(err)) => self.fail(err),
                Err(_) => self.fail("updater stopped unexpectedly"),
            }
        }
        if matches!(self.stage, Stage::Available(_))
            && self.required.is_none()
            && settings.check_for_updates
            && settings.auto_download_updates
            && !self.deferred
        {
            self.act(Action::Download);
        }
    }

    pub fn act(&mut self, action: Action) {
        match action {
            Action::Later => {
                self.deferred = true;
                self.required = None;
                self.recheck = false;
            }
            Action::Retry if self.worker.is_none() => self.check(),
            Action::Download if matches!(self.stage, Stage::Available(_)) => {
                if let Stage::Available(offer) = std::mem::take(&mut self.stage) {
                    self.silent = false;
                    self.start(Stage::Downloading, move || offer.download());
                }
            }
            Action::Restart if matches!(self.stage, Stage::Ready(_)) => {
                if let Stage::Ready(offer) = std::mem::take(&mut self.stage) {
                    self.silent = false;
                    self.start(Stage::Verifying, move || {
                        offer.verify()?;
                        Ok(Stage::Confirmed(offer))
                    });
                }
            }
            _ => {}
        }
    }

    /// Called exclusively from an idle main menu. A Back or Play action
    /// during final verification cancels the pending restart.
    pub fn apply(&mut self, idle: bool) -> bool {
        if !idle || self.deferred {
            if self.required.is_some()
                || matches!(self.stage, Stage::Verifying | Stage::Confirmed(_))
            {
                self.act(Action::Later);
            }
            return false;
        }
        if let Stage::Confirmed(offer) = &self.stage {
            match offer.restart() {
                Ok(()) => {
                    self.stage = Stage::Quiet;
                    return true;
                }
                Err(err) => self.fail(err),
            }
        }
        false
    }

    pub fn notice(&self, settings: &Settings) -> Option<Notice> {
        let required = self.required.is_some();
        if self.deferred || (!required && !settings.check_for_updates) {
            return None;
        }
        let (message, action) = match &self.stage {
            Stage::Checking if required => ("Looking for a compatible version…".into(), None),
            Stage::Waiting => (
                "No compatible build is available yet. Try again later.".into(),
                Some(("Check again", Action::Retry)),
            ),
            Stage::Failed if required => (
                "Couldn't verify the update. Retry or download manually.".into(),
                Some(("Retry", Action::Retry)),
            ),
            Stage::Failed if !self.silent => (
                "Update failed. Your game is unchanged.".into(),
                Some(("Retry", Action::Retry)),
            ),
            Stage::Available(offer) => {
                let size = offer.info.TargetFullRelease.Size.div_ceil(1024 * 1024);
                let version = &offer.release.version;
                (
                    format!("Version {version} available · up to {size} MB"),
                    Some(("Download", Action::Download)),
                )
            }
            Stage::Downloading => {
                let percent = self.progress.load(Ordering::Relaxed);
                (
                    if percent == 100 {
                        "Checking files…".into()
                    } else {
                        format!("Downloading update · {percent}%")
                    },
                    None,
                )
            }
            Stage::Ready(offer) => (
                format!("Version {} ready", offer.release.version),
                Some(("Restart & play", Action::Restart)),
            ),
            Stage::Verifying | Stage::Confirmed(_) => ("Verifying update…".into(), None),
            _ => return None,
        };
        Some(Notice {
            message,
            action,
            manual: matches!(self.stage, Stage::Failed),
            required,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_checks_stay_offline_but_explicit_multiplayer_errors_are_visible() {
        let mut updater = Updater::default();
        let settings = Settings {
            check_for_updates: false,
            ..Settings::default()
        };
        updater.poll(&settings);
        assert!(updater.worker.is_none());
        assert!(updater.notice(&settings).is_none());
        updater.required = Some(60);
        updater.stage = Stage::Waiting;
        let notice = updater.notice(&settings).unwrap();
        assert!(notice.required);
        assert!(matches!(notice.action, Some((_, Action::Retry))));
        assert!(!notice.manual);
        updater.act(Action::Later);
        assert!(updater.required.is_none());
        assert!(updater.notice(&settings).is_none());
    }

    #[test]
    fn errors_before_the_first_byte_are_visible_only_for_a_requested_update() {
        let settings = Settings::default();
        let mut updater = Updater {
            stage: Stage::Failed,
            silent: true,
            ..Updater::default()
        };
        assert!(updater.notice(&settings).is_none());
        updater.silent = false;
        let notice = updater.notice(&settings).unwrap();
        assert!(notice.manual);
        assert!(matches!(notice.action, Some((_, Action::Retry))));
    }

    #[test]
    fn leaving_the_menu_during_final_verification_cancels_restart() {
        let mut updater = Updater {
            stage: Stage::Verifying,
            ..Updater::default()
        };
        assert!(!updater.apply(false));
        assert!(updater.deferred);
        assert!(!updater.apply(true));
    }
}
