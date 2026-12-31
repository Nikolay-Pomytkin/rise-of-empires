//! A short lease for each reporting game process or browser tab. Only the
//! deduplicated totals leave the server, and nothing goes to the event log.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use protocol::telemetry::{Presence, PresenceMode};
use serde::Serialize;

use crate::events::{Rates, Store};

// The game checks in every 30s, but a background browser can throttle
// timers to once a minute. Allow for a missed check-in.
const TTL: Duration = Duration::from_secs(150);
// Separate from /events so a busy network can't spend its allowance of
// match reports on heartbeats. Even at full rate for an entire TTL the
// number of runs fits under the hard memory limit.
pub(crate) const RATES: Rates = Rates {
    address_burst: 40.0,
    address_per_second: 4.0,
    overall_burst: 2000.0,
    overall_per_second: 128.0,
};
const MAX_RUNS: usize = 32_768;

struct Run {
    seen: Instant,
    mode_since: Instant,
    mode: Option<PresenceMode>,
    seq: u32,
    open: bool,
    web: bool,
}

impl Run {
    fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.seen) < TTL
    }

    // A menu left open in another tab must not periodically replace an
    // ongoing game. For two games prefer the most recent mode change.
    fn priority(&self) -> (u8, Instant) {
        let rank = match self.mode {
            None => 0,
            Some(PresenceMode::Menu) => 1,
            Some(_) => 2,
        };
        (rank, self.mode_since)
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    // The same installation can run several tabs or instances. Closing
    // one only affects that run.
    runs: Mutex<HashMap<(String, String), Run>>,
}

#[derive(Default, Serialize)]
struct Modes {
    menu: usize,
    tutorial: usize,
    campaign: usize,
    single_player: usize,
    multiplayer: usize,
    replay: usize,
    unknown: usize,
}

impl Modes {
    fn count(&mut self, mode: Option<PresenceMode>) {
        match mode {
            Some(PresenceMode::Menu) => self.menu += 1,
            Some(PresenceMode::Tutorial) => self.tutorial += 1,
            Some(PresenceMode::Campaign) => self.campaign += 1,
            Some(PresenceMode::SinglePlayer) => self.single_player += 1,
            Some(PresenceMode::Multiplayer) => self.multiplayer += 1,
            Some(PresenceMode::Replay) => self.replay += 1,
            None => self.unknown += 1,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct Counts {
    total: usize,
    web: usize,
    native: usize,
    expires_after_secs: u64,
    modes: Modes,
}

impl Registry {
    /// False only if full. Keep a closed run's sequence until expiry too,
    /// so an older heartbeat arriving after a close cannot reopen the tab.
    pub(crate) fn record(&self, report: Presence, now: Instant) -> bool {
        let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (report.install, report.session);
        let mut mode_since = now;
        if let Some(previous) = runs.get(&key) {
            if previous.fresh(now) {
                if report.seq <= previous.seq {
                    return true;
                }
                if previous.open && previous.mode == report.mode {
                    mode_since = previous.mode_since;
                }
            }
        } else if runs.len() >= MAX_RUNS {
            return false;
        }
        runs.insert(
            key,
            Run {
                seen: now,
                mode_since,
                mode: report.mode,
                seq: report.seq,
                open: report.open,
                web: report.platform == "web",
            },
        );
        true
    }

    /// Forget expired identifiers even when nobody has Live Ops open.
    pub(crate) fn reap(&self, now: Instant) {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|_, run| run.fresh(now));
    }

    pub(crate) fn counts(&self, now: Instant) -> Counts {
        let runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let mut installs = HashMap::new();
        for ((install, session), run) in runs.iter() {
            if run.open && run.fresh(now) {
                let chosen = installs.entry(install).or_insert((session, run));
                if (run.priority(), session) > (chosen.1.priority(), chosen.0) {
                    *chosen = (session, run);
                }
            }
        }
        let total = installs.len();
        let mut modes = Modes::default();
        let mut web = 0;
        for (_, run) in installs.values() {
            web += usize::from(run.web);
            modes.count(run.mode);
        }
        Counts {
            total,
            web,
            native: total - web,
            expires_after_secs: TTL.as_secs(),
            modes,
        }
    }
}

pub(crate) fn bucket_start(at: i64) -> i64 {
    at - at.rem_euclid(crate::SAMPLE_EVERY.as_secs() as i64)
}

/// Observe a server-wide snapshot at the Live Ops refresh cadence even
/// when nobody has the dashboard open. No identifiers leave the registry.
pub(crate) async fn sample(registry: Arc<Registry>, store: Arc<Store>) {
    let mut ticks = tokio::time::interval(Duration::from_secs(5));
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut saved = None;
    loop {
        ticks.tick().await;
        if !store.answering() {
            continue;
        }
        let at = crate::unix_now();
        let bucket = bucket_start(at);
        let counts = registry.counts(Instant::now());
        if saved.is_some_and(|(last, total)| last == bucket && total >= counts.total) {
            continue;
        }
        match store
            .keep_presence_peak(at, counts.web as i32, counts.native as i32)
            .await
        {
            Ok(()) => saved = Some((bucket, counts.total)),
            Err(err) => tracing::warn!("could not record open game totals: {err}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(session: char, seq: u32, open: bool) -> Presence {
        Presence {
            install: "a".repeat(32),
            session: session.to_string().repeat(16),
            mode: None,
            platform: "web".into(),
            seq,
            open,
        }
    }

    #[test]
    fn one_install_keeps_its_game_mode_between_background_heartbeats() {
        use PresenceMode::*;
        let registry = Registry::default();
        let start = Instant::now();
        let record = |seconds, id, seq, mode| {
            let mut report = tab(id, seq, true);
            report.mode = mode;
            let now = start + Duration::from_secs(seconds);
            registry.record(report, now);
            let counts = registry.counts(now);
            assert_eq!(counts.total, 1);
            counts.modes
        };
        assert_eq!(record(0, 'a', 1, None).unknown, 1);
        assert_eq!(record(1, 'b', 1, Some(Menu)).menu, 1);
        assert_eq!(record(2, 'a', 2, Some(Tutorial)).tutorial, 1);
        assert_eq!(record(3, 'b', 2, Some(Menu)).tutorial, 1);
        assert_eq!(record(4, 'b', 3, Some(Campaign)).campaign, 1);
        assert_eq!(record(5, 'a', 3, Some(Tutorial)).campaign, 1);
        assert_eq!(record(6, 'a', 4, Some(SinglePlayer)).single_player, 1);
        assert_eq!(record(7, 'a', 5, Some(Multiplayer)).multiplayer, 1);
        assert_eq!(record(8, 'b', 4, Some(Replay)).replay, 1);
        // Out-of-order change cannot supersede a replay, but a close can.
        assert_eq!(record(9, 'a', 4, Some(Menu)).replay, 1);
        let now = start + Duration::from_secs(10);
        registry.record(tab('b', 5, false), now);
        assert_eq!(registry.counts(now).modes.multiplayer, 1);
    }

    #[test]
    fn delayed_requests_cannot_reopen_or_close_a_newer_tab_state() {
        let registry = Registry::default();
        let now = Instant::now();
        registry.record(tab('a', 2, false), now);
        registry.record(tab('a', 1, true), now);
        assert_eq!(registry.counts(now).total, 0);
        // The same tab comes back from the back/forward cache.
        registry.record(tab('a', 3, true), now);
        registry.record(tab('a', 2, false), now);
        assert_eq!(registry.counts(now).total, 1);
    }

    #[test]
    fn each_tab_expires_independently_and_duplicates_do_not_renew_it() {
        let registry = Registry::default();
        let start = Instant::now();
        let later = start + Duration::from_secs(60);
        registry.record(tab('a', 1, true), start);
        registry.record(tab('b', 1, true), start);
        registry.record(tab('c', 1, false), start);
        registry.record(tab('a', 2, true), later);
        registry.record(tab('b', 1, true), later);
        assert_eq!(registry.counts(start + TTL).total, 1);
        registry.reap(start + TTL);
        assert_eq!(registry.runs.lock().unwrap().len(), 1);
        // A read between sweeps must still immediately drop expired runs.
        assert_eq!(registry.counts(later + TTL).total, 0);
        registry.reap(later + TTL);
        assert!(registry.runs.lock().unwrap().is_empty());
    }
}
