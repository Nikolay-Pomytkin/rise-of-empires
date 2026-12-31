//! A short lease for each reporting game process or browser tab. Only the
//! deduplicated totals leave the server, and nothing goes to the event log.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use protocol::telemetry::Presence;
use serde::Serialize;

use crate::events::Rates;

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
    seq: u32,
    open: bool,
    web: bool,
}

impl Run {
    fn fresh(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.seen) < TTL
    }
}

#[derive(Default)]
pub(crate) struct Registry {
    // The same installation can run several tabs or instances. Closing
    // one only affects that run.
    runs: Mutex<HashMap<(String, String), Run>>,
}

#[derive(Serialize)]
pub(crate) struct Counts {
    total: usize,
    web: usize,
    native: usize,
    expires_after_secs: u64,
}

impl Registry {
    /// False only if full. Keep a closed run's sequence until expiry too,
    /// so an older heartbeat arriving after a close cannot reopen the tab.
    pub(crate) fn record(&self, report: Presence, now: Instant) -> bool {
        let mut runs = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (report.install, report.session);
        if let Some(previous) = runs.get(&key) {
            if previous.fresh(now) && report.seq <= previous.seq {
                return true;
            }
        } else if runs.len() >= MAX_RUNS {
            return false;
        }
        runs.insert(
            key,
            Run {
                seen: now,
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
        for ((install, _), run) in runs.iter() {
            if run.open && run.fresh(now) {
                // If a settings file was copied across platforms, count
                // the install only once, on the last platform seen.
                let latest = installs.entry(install).or_insert(run);
                if run.seen > latest.seen {
                    *latest = run;
                }
            }
        }
        let total = installs.len();
        let web = installs.values().filter(|run| run.web).count();
        Counts {
            total,
            web,
            native: total - web,
            expires_after_secs: TTL.as_secs(),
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
            platform: "web".into(),
            seq,
            open,
        }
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
